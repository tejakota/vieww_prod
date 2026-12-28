//! X3DH: two people who have never spoken agree on a secret, with one of
//! them offline.
//!
//! Each account publishes a *bundle* of public keys: its identity, a signed
//! prekey (changed now and then, signed by the identity so a server cannot
//! substitute its own), and a handful of one-time prekeys (each used once
//! and deleted). Somebody starting a conversation fetches the bundle, makes
//! an ephemeral key, and does four Diffie–Hellman agreements; the other
//! side, whenever it next comes online, does the same four from its private
//! halves and arrives at the same secret.
//!
//! From Signal's "The X3DH Key Agreement Protocol" (Marlinspike & Perrin),
//! with curve X25519 and hash SHA-256. The identity here is a pair of keys:
//! X25519 for the agreements and Ed25519 for the prekey's signature, where
//! Signal uses one key for both through XEdDSA.

use ed25519_dalek::{Signer, SigningKey, Verifier, VerifyingKey};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

use crate::{bytes, random, Error};

const INFO: &[u8] = b"travelnn/x3dh/1";

/// An account's long-term secret keys. Kept in its vault.
#[derive(Clone, Serialize, Deserialize)]
pub struct Identity {
    #[serde(with = "bytes::array")]
    dh: [u8; 32],
    #[serde(with = "bytes::array")]
    sign: [u8; 32],
}

/// What the world sees of an [`Identity`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityPublic {
    #[serde(with = "bytes::array")]
    pub dh: [u8; 32],
    #[serde(with = "bytes::array")]
    pub sign: [u8; 32],
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Identity({})", self.public().fingerprint())
    }
}

impl Identity {
    #[must_use]
    pub fn generate() -> Self {
        Self { dh: random(), sign: random() }
    }

    #[must_use]
    pub fn public(&self) -> IdentityPublic {
        IdentityPublic {
            dh: PublicKey::from(&StaticSecret::from(self.dh)).to_bytes(),
            sign: SigningKey::from_bytes(&self.sign).verifying_key().to_bytes(),
        }
    }

    fn secret(&self) -> StaticSecret {
        StaticSecret::from(self.dh)
    }
}

impl IdentityPublic {
    /// A short code two people can read to each other to check that no
    /// server sits between them: the first sixty bits of a hash of both keys.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        use sha2::Digest;
        let digest = Sha256::new().chain_update(self.dh).chain_update(self.sign).finalize();
        let digits: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
        digits.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
    }

    /// The bytes both sides bind into everything they encrypt.
    fn bytes(&self) -> [u8; 64] {
        let mut out = [0u8; 64];
        out[..32].copy_from_slice(&self.dh);
        out[32..].copy_from_slice(&self.sign);
        out
    }
}

/// A prekey's secret half.
#[derive(Clone, Serialize, Deserialize)]
pub struct PreKeySecret {
    pub id: u32,
    #[serde(with = "bytes::array")]
    secret: [u8; 32],
}

impl PreKeySecret {
    fn generate(id: u32) -> Self {
        Self { id, secret: random() }
    }

    #[must_use]
    pub fn public(&self) -> [u8; 32] {
        PublicKey::from(&StaticSecret::from(self.secret)).to_bytes()
    }

    pub(crate) fn secret(&self) -> StaticSecret {
        StaticSecret::from(self.secret)
    }
}

/// The prekeys an account holds the secrets of. Kept in its vault.
#[derive(Clone, Serialize, Deserialize)]
pub struct PreKeys {
    pub signed: PreKeySecret,
    #[serde(with = "bytes::array")]
    pub signature: [u8; 64],
    pub one_time: Vec<PreKeySecret>,
    next_id: u32,
}

impl PreKeys {
    /// A signed prekey and `count` one-time prekeys for `identity`.
    #[must_use]
    pub fn generate(identity: &Identity, count: u32) -> Self {
        let signed = PreKeySecret::generate(1);
        let signature = SigningKey::from_bytes(&identity.sign).sign(&signed.public()).to_bytes();
        let mut keys = Self { signed, signature, one_time: Vec::new(), next_id: 2 };
        keys.refill(count);
        keys
    }

    /// Make `count` more one-time prekeys; the ones made.
    pub fn refill(&mut self, count: u32) -> Vec<OneTime> {
        let mut made = Vec::new();
        for _ in 0..count {
            let key = PreKeySecret::generate(self.next_id);
            self.next_id += 1;
            made.push(OneTime { id: key.id, key: key.public() });
            self.one_time.push(key);
        }
        made
    }

    /// What to publish.
    #[must_use]
    pub fn published(&self, identity: &Identity) -> Published {
        Published {
            identity: identity.public(),
            signed_id: self.signed.id,
            signed: self.signed.public(),
            signature: self.signature,
            one_time: self.one_time.iter().map(|k| OneTime { id: k.id, key: k.public() }).collect(),
        }
    }
}

/// A one-time prekey's public half.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OneTime {
    pub id: u32,
    #[serde(with = "bytes::array")]
    pub key: [u8; 32],
}

/// Everything an account publishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Published {
    pub identity: IdentityPublic,
    pub signed_id: u32,
    #[serde(with = "bytes::array")]
    pub signed: [u8; 32],
    #[serde(with = "bytes::array")]
    pub signature: [u8; 64],
    pub one_time: Vec<OneTime>,
}

/// What a server hands to somebody starting a conversation: the published
/// keys with at most one one-time prekey, which it then forgets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bundle {
    pub identity: IdentityPublic,
    pub signed_id: u32,
    #[serde(with = "bytes::array")]
    pub signed: [u8; 32],
    #[serde(with = "bytes::array")]
    pub signature: [u8; 64],
    pub one_time: Option<OneTime>,
}

/// What the starter sends ahead of their first message, in the clear: which
/// keys they used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Initial {
    pub identity: IdentityPublic,
    #[serde(with = "bytes::array")]
    pub ephemeral: [u8; 32],
    pub signed_id: u32,
    pub one_time_id: Option<u32>,
}

/// The outcome: the secret, and the two identities both sides bind into
/// every message, so a message cannot be replayed into another conversation.
#[derive(Clone, PartialEq, Eq)]
pub struct Agreed {
    pub secret: [u8; 32],
    pub associated: Vec<u8>,
}

fn kdf(parts: &[[u8; 32]]) -> [u8; 32] {
    // 32 bytes of 0xFF first, as the specification asks for X25519.
    let mut input = vec![0xFFu8; 32];
    for part in parts {
        input.extend_from_slice(part);
    }
    let mut out = [0u8; 32];
    // A 32-byte output is always within HKDF's limit.
    let _ = Hkdf::<Sha256>::new(Some(&[0u8; 32]), &input).expand(INFO, &mut out);
    out
}

fn associated(starter: &IdentityPublic, receiver: &IdentityPublic) -> Vec<u8> {
    let mut out = starter.bytes().to_vec();
    out.extend_from_slice(&receiver.bytes());
    out
}

/// Start: agree a secret with the owner of `bundle`.
///
/// # Errors
/// [`Error::BadSignature`] if the signed prekey was not signed by the
/// bundle's identity — a server (or anybody between) swapped it.
pub fn initiate(me: &Identity, bundle: &Bundle) -> Result<(Agreed, Initial), Error> {
    let verifier = VerifyingKey::from_bytes(&bundle.identity.sign).map_err(|_| Error::BadSignature)?;
    verifier
        .verify(&bundle.signed, &ed25519_dalek::Signature::from_bytes(&bundle.signature))
        .map_err(|_| Error::BadSignature)?;
    let ephemeral = StaticSecret::from(random::<32>());
    let (their_identity, their_signed) = (PublicKey::from(bundle.identity.dh), PublicKey::from(bundle.signed));
    let mut parts = vec![
        me.secret().diffie_hellman(&their_signed).to_bytes(),
        ephemeral.diffie_hellman(&their_identity).to_bytes(),
        ephemeral.diffie_hellman(&their_signed).to_bytes(),
    ];
    if let Some(one_time) = &bundle.one_time {
        parts.push(ephemeral.diffie_hellman(&PublicKey::from(one_time.key)).to_bytes());
    }
    let initial = Initial {
        identity: me.public(),
        ephemeral: PublicKey::from(&ephemeral).to_bytes(),
        signed_id: bundle.signed_id,
        one_time_id: bundle.one_time.map(|k| k.id),
    };
    Ok((Agreed { secret: kdf(&parts), associated: associated(&me.public(), &bundle.identity) }, initial))
}

/// Answer: arrive at the secret the starter did. The one-time prekey it
/// names is deleted, so the same first message cannot be answered twice.
///
/// # Errors
/// [`Error::UnknownPreKey`] if it names a prekey this account does not hold
/// (or has already used).
pub fn respond(me: &Identity, prekeys: &mut PreKeys, initial: &Initial) -> Result<Agreed, Error> {
    if initial.signed_id != prekeys.signed.id {
        return Err(Error::UnknownPreKey);
    }
    let (their_identity, their_ephemeral) = (PublicKey::from(initial.identity.dh), PublicKey::from(initial.ephemeral));
    let signed = prekeys.signed.secret();
    let mut parts = vec![
        signed.diffie_hellman(&their_identity).to_bytes(),
        me.secret().diffie_hellman(&their_ephemeral).to_bytes(),
        signed.diffie_hellman(&their_ephemeral).to_bytes(),
    ];
    if let Some(id) = initial.one_time_id {
        let at = prekeys.one_time.iter().position(|k| k.id == id).ok_or(Error::UnknownPreKey)?;
        let used = prekeys.one_time.remove(at);
        parts.push(used.secret().diffie_hellman(&their_ephemeral).to_bytes());
    }
    Ok(Agreed { secret: kdf(&parts), associated: associated(&initial.identity, &me.public()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle_of(identity: &Identity, prekeys: &PreKeys, with_one_time: bool) -> Bundle {
        let published = prekeys.published(identity);
        Bundle {
            identity: published.identity,
            signed_id: published.signed_id,
            signed: published.signed,
            signature: published.signature,
            one_time: with_one_time.then(|| published.one_time[0]),
        }
    }

    #[test]
    fn both_sides_arrive_at_the_same_secret() {
        for with_one_time in [true, false] {
            let (asha, teja) = (Identity::generate(), Identity::generate());
            let mut tejas = PreKeys::generate(&teja, 5);
            let bundle = bundle_of(&teja, &tejas, with_one_time);
            let (hers, initial) = initiate(&asha, &bundle).unwrap();
            let his = respond(&teja, &mut tejas, &initial).unwrap();
            assert_eq!(hers.secret, his.secret);
            assert_eq!(hers.associated, his.associated);
            assert_eq!(tejas.one_time.len(), if with_one_time { 4 } else { 5 }, "a one-time prekey is used once");
            if with_one_time {
                assert_eq!(respond(&teja, &mut tejas, &initial).err(), Some(Error::UnknownPreKey), "and not twice");
            }
        }
    }

    #[test]
    fn every_conversation_has_its_own_secret() {
        let (asha, teja) = (Identity::generate(), Identity::generate());
        let tejas = PreKeys::generate(&teja, 5);
        let bundle = bundle_of(&teja, &tejas, true);
        let (first, _) = initiate(&asha, &bundle).unwrap();
        let (second, _) = initiate(&asha, &bundle).unwrap();
        assert_ne!(first.secret, second.secret, "a fresh ephemeral key each time");
    }

    #[test]
    fn a_prekey_the_identity_did_not_sign_is_refused() {
        let (asha, teja, mallory) = (Identity::generate(), Identity::generate(), Identity::generate());
        let tejas = PreKeys::generate(&teja, 1);
        // A server swaps in a prekey it holds the secret of.
        let mut swapped = bundle_of(&teja, &tejas, true);
        swapped.signed = PreKeys::generate(&mallory, 0).signed.public();
        assert_eq!(initiate(&asha, &swapped).err(), Some(Error::BadSignature));
        // Or swaps the whole bundle for its own: it verifies, but the
        // fingerprint is not Teja's, which is what people compare.
        let mallorys = PreKeys::generate(&mallory, 1);
        let whole = bundle_of(&mallory, &mallorys, true);
        assert!(initiate(&asha, &whole).is_ok());
        assert_ne!(whole.identity.fingerprint(), teja.public().fingerprint());
    }

    #[test]
    fn somebody_listening_cannot_answer() {
        let (asha, teja, eve) = (Identity::generate(), Identity::generate(), Identity::generate());
        let tejas = PreKeys::generate(&teja, 1);
        let (hers, initial) = initiate(&asha, &bundle_of(&teja, &tejas, true)).unwrap();
        // Eve has everything that crossed the wire and her own keys.
        let mut eves = PreKeys::generate(&eve, 1);
        eves.signed.id = initial.signed_id;
        eves.one_time[0].id = initial.one_time_id.unwrap();
        let guess = respond(&eve, &mut eves, &initial).unwrap();
        assert_ne!(guess.secret, hers.secret);
    }

    #[test]
    fn keys_survive_the_vault() {
        let identity = Identity::generate();
        let prekeys = PreKeys::generate(&identity, 3);
        let text = serde_json::to_string(&(&identity, &prekeys)).unwrap();
        let (back, keys): (Identity, PreKeys) = serde_json::from_str(&text).unwrap();
        assert_eq!(back.public(), identity.public());
        assert_eq!(keys.published(&back), prekeys.published(&identity));
        assert_eq!(identity.public().fingerprint().len(), 19, "four groups of four");
    }
}
