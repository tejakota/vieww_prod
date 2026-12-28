//! The Double Ratchet: after the first secret, a new key for every message.
//!
//! Two ratchets turn together. The *symmetric* one steps a chain key forward
//! with each message, so a key that leaks opens one message and not the ones
//! before it. The *Diffie–Hellman* one mixes in a fresh key agreement every
//! time the conversation changes direction, so a compromise heals: once both
//! sides have spoken again, what an attacker learnt opens nothing new.
//!
//! From Signal's "The Double Ratchet Algorithm" (Perrin & Marlinspike):
//! X25519, HKDF-SHA256 for the root chain, HMAC-SHA256 for the message
//! chains, AES-256-GCM as the AEAD, with the header bound in as associated
//! data.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

use crate::{bytes, random, Error};

/// Messages a chain will skip over to reach one that arrived early.
pub const MAX_SKIP: u32 = 256;
/// Skipped keys kept for stragglers, in all.
const KEEP_SKIPPED: usize = 512;

/// What rides with each message in the clear (and is authenticated).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    /// The sender's current ratchet key.
    #[serde(with = "bytes::array")]
    pub dh: [u8; 32],
    /// How many messages the sender's previous chain had.
    pub previous: u32,
    /// This message's place in its chain.
    pub n: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub header: Header,
    #[serde(with = "bytes::vec")]
    pub body: Vec<u8>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Skipped {
    #[serde(with = "bytes::array")]
    dh: [u8; 32],
    n: u32,
    #[serde(with = "bytes::array")]
    key: [u8; 32],
}

/// One side of a conversation. Kept in the vault between messages.
#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    #[serde(with = "bytes::array")]
    our_secret: [u8; 32],
    their_key: Option<[u8; 32]>,
    #[serde(with = "bytes::array")]
    root: [u8; 32],
    sending: Option<[u8; 32]>,
    receiving: Option<[u8; 32]>,
    sent: u32,
    received: u32,
    previous: u32,
    skipped: Vec<Skipped>,
    /// Bound into every message: the two identities, from X3DH.
    #[serde(with = "bytes::vec")]
    associated: Vec<u8>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").field("sent", &self.sent).field("received", &self.received).finish_non_exhaustive()
    }
}

/// The root chain: a DH output in, a new root and a new chain key out.
fn kdf_root(root: &[u8; 32], dh: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    let mut out = [0u8; 64];
    let _ = Hkdf::<Sha256>::new(Some(root), dh).expand(b"travelnn/ratchet/root/1", &mut out);
    let (mut next, mut chain) = ([0u8; 32], [0u8; 32]);
    next.copy_from_slice(&out[..32]);
    chain.copy_from_slice(&out[32..]);
    (next, chain)
}

/// A message chain's step: the next chain key, and this message's key.
fn kdf_chain(chain: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    let mac = |byte: u8| -> [u8; 32] {
        // An HMAC key of any length is accepted.
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(chain).unwrap_or_else(|_| unreachable!());
        mac.update(&[byte]);
        mac.finalize().into_bytes().into()
    };
    (mac(0x02), mac(0x01))
}

fn seal(key: &[u8; 32], associated: &[u8], plain: &[u8]) -> Vec<u8> {
    // A message key is used exactly once, so its nonce is fixed; the key and
    // nonce are both stretched from it, as the specification suggests.
    let mut out = [0u8; 44];
    let _ = Hkdf::<Sha256>::new(Some(&[0u8; 32]), key).expand(b"travelnn/ratchet/message/1", &mut out);
    Aes256Gcm::new_from_slice(&out[..32])
        .ok()
        .and_then(|cipher| cipher.encrypt(Nonce::from_slice(&out[32..]), Payload { msg: plain, aad: associated }).ok())
        .unwrap_or_default()
}

fn open(key: &[u8; 32], associated: &[u8], body: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = [0u8; 44];
    let _ = Hkdf::<Sha256>::new(Some(&[0u8; 32]), key).expand(b"travelnn/ratchet/message/1", &mut out);
    Aes256Gcm::new_from_slice(&out[..32])
        .map_err(|_| Error::Malformed)?
        .decrypt(Nonce::from_slice(&out[32..]), Payload { msg: body, aad: associated })
        .map_err(|_| Error::Tampered)
}

impl Session {
    /// The starter's side, from the X3DH secret and the other's signed
    /// prekey (which serves as their first ratchet key).
    #[must_use]
    pub fn starting(secret: [u8; 32], associated: Vec<u8>, their_signed_prekey: [u8; 32]) -> Self {
        let ours = StaticSecret::from(random::<32>());
        let (root, sending) = kdf_root(&secret, &ours.diffie_hellman(&PublicKey::from(their_signed_prekey)).to_bytes());
        Self {
            our_secret: ours.to_bytes(),
            their_key: Some(their_signed_prekey),
            root,
            sending: Some(sending),
            receiving: None,
            sent: 0,
            received: 0,
            previous: 0,
            skipped: Vec::new(),
            associated,
        }
    }

    /// The answerer's side, from the X3DH secret and their own signed prekey.
    #[must_use]
    pub fn answering(secret: [u8; 32], associated: Vec<u8>, our_signed_prekey: &crate::x3dh::PreKeySecret) -> Self {
        Self {
            our_secret: our_signed_prekey.secret().to_bytes(),
            their_key: None,
            root: secret,
            sending: None,
            receiving: None,
            sent: 0,
            received: 0,
            previous: 0,
            skipped: Vec::new(),
            associated,
        }
    }

    fn bound(&self, header: &Header) -> Vec<u8> {
        let mut out = self.associated.clone();
        out.extend_from_slice(&header.dh);
        out.extend_from_slice(&header.previous.to_be_bytes());
        out.extend_from_slice(&header.n.to_be_bytes());
        out
    }

    /// Encrypt the next message.
    ///
    /// # Errors
    /// [`Error::Malformed`] if this side has not yet heard from the other
    /// and so has no chain to send on (an answerer speaking first).
    pub fn encrypt(&mut self, plain: &[u8]) -> Result<Message, Error> {
        let chain = self.sending.ok_or(Error::Malformed)?;
        let (next, key) = kdf_chain(&chain);
        self.sending = Some(next);
        let header = Header {
            dh: PublicKey::from(&StaticSecret::from(self.our_secret)).to_bytes(),
            previous: self.previous,
            n: self.sent,
        };
        self.sent += 1;
        Ok(Message { body: seal(&key, &self.bound(&header), plain), header })
    }

    /// Decrypt a message, in whatever order it arrived.
    ///
    /// The session is changed only if the message opens: a forgery leaves it
    /// exactly as it was.
    ///
    /// # Errors
    /// [`Error::Tampered`] if it does not open; [`Error::TooFarAhead`] if it
    /// claims a place more than [`MAX_SKIP`] ahead.
    pub fn decrypt(&mut self, message: &Message) -> Result<Vec<u8>, Error> {
        let header = &message.header;
        let bound = self.bound(header);
        // One that was skipped over earlier, arriving late.
        if let Some(at) = self.skipped.iter().position(|s| s.dh == header.dh && s.n == header.n) {
            let plain = open(&self.skipped[at].key, &bound, &message.body)?;
            self.skipped.remove(at);
            return Ok(plain);
        }
        let mut next = self.clone();
        if next.their_key != Some(header.dh) {
            // A new ratchet key: finish their old chain, then turn the DH ratchet.
            next.skip_to(header.previous)?;
            next.previous = next.sent;
            next.sent = 0;
            next.received = 0;
            next.their_key = Some(header.dh);
            let theirs = PublicKey::from(header.dh);
            let (root, receiving) = kdf_root(&next.root, &StaticSecret::from(next.our_secret).diffie_hellman(&theirs).to_bytes());
            let ours = StaticSecret::from(random::<32>());
            let (root, sending) = kdf_root(&root, &ours.diffie_hellman(&theirs).to_bytes());
            next.root = root;
            next.receiving = Some(receiving);
            next.sending = Some(sending);
            next.our_secret = ours.to_bytes();
        }
        next.skip_to(header.n)?;
        let chain = next.receiving.ok_or(Error::Tampered)?;
        let (advanced, key) = kdf_chain(&chain);
        let plain = open(&key, &bound, &message.body)?;
        next.receiving = Some(advanced);
        next.received += 1;
        *self = next;
        Ok(plain)
    }

    /// Step the receiving chain to message `until`, keeping the keys passed
    /// over for messages still on their way.
    fn skip_to(&mut self, until: u32) -> Result<(), Error> {
        if until > self.received.saturating_add(MAX_SKIP) {
            return Err(Error::TooFarAhead);
        }
        let (Some(mut chain), Some(dh)) = (self.receiving, self.their_key) else {
            return Ok(());
        };
        while self.received < until {
            let (next, key) = kdf_chain(&chain);
            chain = next;
            self.skipped.push(Skipped { dh, n: self.received, key });
            self.received += 1;
        }
        self.receiving = Some(chain);
        if self.skipped.len() > KEEP_SKIPPED {
            let excess = self.skipped.len() - KEEP_SKIPPED;
            self.skipped.drain(..excess);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::x3dh::{Identity, PreKeys};

    /// Two sessions over an X3DH agreement.
    fn pair() -> (Session, Session) {
        let teja = Identity::generate();
        let prekeys = PreKeys::generate(&teja, 0);
        let (secret, associated) = ([9u8; 32], b"asha+teja".to_vec());
        (
            Session::starting(secret, associated.clone(), prekeys.signed.public()),
            Session::answering(secret, associated, &prekeys.signed),
        )
    }

    #[test]
    fn a_conversation_goes_back_and_forth() {
        let (mut asha, mut teja) = pair();
        assert_eq!(teja.encrypt(b"too early").err(), Some(Error::Malformed), "the answerer cannot speak first");
        for round in 0..6u8 {
            let text = format!("from asha {round}");
            let message = asha.encrypt(text.as_bytes()).unwrap();
            assert_eq!(teja.decrypt(&message).unwrap(), text.as_bytes());
            for reply in 0..round % 3 + 1 {
                let text = format!("from teja {round}.{reply}");
                let message = teja.encrypt(text.as_bytes()).unwrap();
                assert_eq!(asha.decrypt(&message).unwrap(), text.as_bytes());
            }
        }
    }

    #[test]
    fn every_message_has_its_own_key_and_every_turn_a_new_ratchet_key() {
        let (mut asha, mut teja) = pair();
        let first = asha.encrypt(b"same words").unwrap();
        let second = asha.encrypt(b"same words").unwrap();
        assert_ne!(first.body, second.body);
        assert_eq!(first.header.dh, second.header.dh, "one chain while one side speaks");
        teja.decrypt(&first).unwrap();
        teja.decrypt(&second).unwrap();
        let reply = teja.encrypt(b"hello").unwrap();
        asha.decrypt(&reply).unwrap();
        let third = asha.encrypt(b"same words").unwrap();
        assert_ne!(third.header.dh, first.header.dh, "a new DH key once the other side has spoken");
        assert_eq!((third.header.previous, third.header.n), (2, 0));
    }

    #[test]
    fn messages_arrive_out_of_order_late_and_never_twice() {
        let (mut asha, mut teja) = pair();
        let sent: Vec<Message> = (0..5u8).map(|i| asha.encrypt(&[i]).unwrap()).collect();
        for index in [3usize, 0, 4, 1] {
            assert_eq!(teja.decrypt(&sent[index]).unwrap(), [index as u8]);
        }
        // Across a turn of the ratchet, the straggler still opens.
        let reply = teja.encrypt(b"got most of them").unwrap();
        asha.decrypt(&reply).unwrap();
        let after = asha.encrypt(b"new chain").unwrap();
        assert_eq!(teja.decrypt(&after).unwrap(), b"new chain");
        assert_eq!(teja.decrypt(&sent[2]).unwrap(), [2]);
        // A replay does not.
        assert_eq!(teja.decrypt(&sent[2]), Err(Error::Tampered));
        assert_eq!(teja.decrypt(&after), Err(Error::Tampered));
    }

    #[test]
    fn a_forgery_opens_nothing_and_breaks_nothing() {
        let (mut asha, mut teja) = pair();
        let real = asha.encrypt(b"meet at the station").unwrap();
        let mut bent = real.clone();
        bent.body[0] ^= 1;
        assert_eq!(teja.decrypt(&bent), Err(Error::Tampered));
        let mut moved = real.clone();
        moved.header.n = 7;
        assert_eq!(teja.decrypt(&moved), Err(Error::Tampered), "the header is authenticated");
        let mut far = real.clone();
        far.header.n = MAX_SKIP + 5;
        assert_eq!(teja.decrypt(&far), Err(Error::TooFarAhead));
        let mut stranger = real.clone();
        stranger.header.dh = [1u8; 32];
        assert_eq!(teja.decrypt(&stranger), Err(Error::Tampered));
        // After all that, the real one still opens.
        assert_eq!(teja.decrypt(&real).unwrap(), b"meet at the station");
    }

    #[test]
    fn a_stolen_session_stops_working_once_both_have_spoken_again() {
        let (mut asha, mut teja) = pair();
        teja.decrypt(&asha.encrypt(b"one").unwrap()).unwrap();
        // Somebody copies Teja's whole session.
        let mut thief = teja.clone();
        // The conversation turns twice.
        asha.decrypt(&teja.encrypt(b"two").unwrap()).unwrap();
        teja.decrypt(&asha.encrypt(b"three").unwrap()).unwrap();
        asha.decrypt(&teja.encrypt(b"four").unwrap()).unwrap();
        let later = asha.encrypt(b"five").unwrap();
        assert_eq!(thief.decrypt(&later), Err(Error::Tampered), "the copy has fallen behind for good");
        assert_eq!(teja.decrypt(&later).unwrap(), b"five");
    }

    #[test]
    fn a_session_survives_the_vault() {
        let (mut asha, mut teja) = pair();
        teja.decrypt(&asha.encrypt(b"one").unwrap()).unwrap();
        let mut back: Session = serde_json::from_str(&serde_json::to_string(&teja).unwrap()).unwrap();
        assert_eq!(back.decrypt(&asha.encrypt(b"two").unwrap()).unwrap(), b"two");
        assert_eq!(asha.decrypt(&back.encrypt(b"three").unwrap()).unwrap(), b"three");
    }
}
