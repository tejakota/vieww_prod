//! A person's own keys, from their password, and the sealing of their vault.
//!
//! The password never leaves the device. Argon2id stretches it (with a salt
//! the server keeps and anybody may ask for) into a master secret; HKDF
//! splits that into two keys with different jobs:
//!
//! * the **auth key** is what the server is shown to sign in. It proves the
//!   password was known and reveals neither the password nor the vault key.
//! * the **vault key** encrypts everything the person keeps on the server,
//!   and is never sent anywhere.
//!
//! A forgotten password is therefore a lost vault: there is nobody who can
//! reset it, which is the point.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;

use crate::Error;

/// The two keys a password makes.
#[derive(Clone, PartialEq, Eq)]
pub struct Keys {
    pub auth: [u8; 32],
    pub vault: [u8; 32],
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys(..)")
    }
}

/// Argon2id's cost: 19 MiB, two passes, one lane (OWASP's floor for
/// Argon2id). A parameter of the *account*, kept beside its salt, so it can
/// be raised for new accounts without locking out old ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Cost {
    pub memory_kib: u32,
    pub passes: u32,
}

impl Default for Cost {
    fn default() -> Self {
        Self { memory_kib: 19 * 1024, passes: 2 }
    }
}

/// The keys for `username` and `password` under `salt`.
///
/// The username is stretched in with the password, so the same password on
/// two accounts makes unrelated keys even if a server handed both the same
/// salt.
///
/// # Errors
/// [`Error::Malformed`] if the cost is one Argon2 refuses.
pub fn derive(username: &str, password: &str, salt: &[u8; 16], cost: Cost) -> Result<Keys, Error> {
    let params = argon2::Params::new(cost.memory_kib, cost.passes, 1, Some(32)).map_err(|_| Error::Malformed)?;
    let argon = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut salted = salt.to_vec();
    salted.extend_from_slice(username.as_bytes());
    let mut master = [0u8; 32];
    argon.hash_password_into(password.as_bytes(), &salted, &mut master).map_err(|_| Error::Malformed)?;
    let hk = Hkdf::<Sha256>::new(None, &master);
    let mut keys = Keys { auth: [0; 32], vault: [0; 32] };
    hk.expand(b"travelnn/account/auth/1", &mut keys.auth).map_err(|_| Error::Malformed)?;
    hk.expand(b"travelnn/account/vault/1", &mut keys.vault).map_err(|_| Error::Malformed)?;
    Ok(keys)
}

/// Encrypt `plain` under `key`, bound to `context`: the same bytes sealed
/// for one purpose do not open as another. A fresh random nonce leads the
/// result.
#[must_use]
pub fn seal(key: &[u8; 32], context: &[u8], plain: &[u8]) -> Vec<u8> {
    let nonce: [u8; 12] = crate::random();
    let cipher = Aes256Gcm::new(key.into());
    // Encryption with a 12-byte nonce and a 32-byte key cannot fail.
    let sealed = cipher
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: context })
        .unwrap_or_default();
    let mut out = nonce.to_vec();
    out.extend_from_slice(&sealed);
    out
}

/// Decrypt what [`seal`] made.
///
/// # Errors
/// [`Error::Tampered`] if the key, the context or a single bit is wrong.
pub fn open(key: &[u8; 32], context: &[u8], sealed: &[u8]) -> Result<Vec<u8>, Error> {
    if sealed.len() < 12 + 16 {
        return Err(Error::Tampered);
    }
    let (nonce, body) = sealed.split_at(12);
    Aes256Gcm::new(key.into())
        .decrypt(Nonce::from_slice(nonce), Payload { msg: body, aad: context })
        .map_err(|_| Error::Tampered)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small, so the tests are quick; the shape is the same.
    const QUICK: Cost = Cost { memory_kib: 64, passes: 1 };

    #[test]
    fn the_same_password_makes_the_same_keys_and_anything_else_makes_others() {
        let salt = [7u8; 16];
        let keys = derive("teja", "correct horse", &salt, QUICK).unwrap();
        assert_eq!(keys, derive("teja", "correct horse", &salt, QUICK).unwrap());
        assert_ne!(keys.auth, keys.vault, "knowing one key is not knowing the other");
        for other in [
            derive("teja", "correct horsf", &salt, QUICK).unwrap(),
            derive("asha", "correct horse", &salt, QUICK).unwrap(),
            derive("teja", "correct horse", &[8u8; 16], QUICK).unwrap(),
            derive("teja", "correct horse", &salt, Cost { memory_kib: 64, passes: 2 }).unwrap(),
        ] {
            assert_ne!(other.auth, keys.auth);
            assert_ne!(other.vault, keys.vault);
        }
    }

    #[test]
    fn a_vault_opens_for_its_key_and_context_and_nothing_else() {
        let key = [3u8; 32];
        let sealed = seal(&key, b"vault:teja", b"my calendar");
        assert_eq!(open(&key, b"vault:teja", &sealed).unwrap(), b"my calendar");
        assert_eq!(open(&[4u8; 32], b"vault:teja", &sealed), Err(Error::Tampered));
        assert_eq!(open(&key, b"vault:asha", &sealed), Err(Error::Tampered));
        let mut flipped = sealed.clone();
        *flipped.last_mut().unwrap() ^= 1;
        assert_eq!(open(&key, b"vault:teja", &flipped), Err(Error::Tampered));
        assert_eq!(open(&key, b"vault:teja", &sealed[..20]), Err(Error::Tampered));
        // Sealed twice, it is different bytes both times, and neither shows the plaintext.
        let again = seal(&key, b"vault:teja", b"my calendar");
        assert_ne!(sealed, again);
        assert!(!sealed.windows(11).any(|w| w == b"my calendar"));
    }
}
