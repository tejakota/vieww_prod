//! travelnn's encryption. Everything that leaves a device goes through here
//! first, so a server (and whoever holds its database) stores ciphertext and
//! nothing else.
//!
//! The designs are Signal's, from its published specifications; the code is
//! not. The primitives (X25519, Ed25519, AES-256-GCM, HKDF, HMAC, SHA-256,
//! Argon2id) are the RustCrypto and dalek crates.
//!
//! | what leaves the device | how it is protected | Signal's counterpart |
//! |---|---|---|
//! | a person's own data (calendar, trips, keys) | [`account`]: a key stretched from the password, never sent | storage service keys from a master key; Argon2 for the PIN |
//! | a first message to somebody | [`x3dh`]: a shared secret from their published prekeys | X3DH |
//! | every message after it | [`ratchet`]: a new key each message, new DH each turn | Double Ratchet |
//! | a group's plans | [`group`]: one group secret, handed to each member over their ratchet | sender keys |
//!
//! # Where this differs from Signal, on purpose
//!
//! * **One identity per account, not per device.** The identity and prekey
//!   secrets live in the person's encrypted vault, so signing in on a second
//!   device brings them along. Signal gives each device its own identity.
//! * **A separate Ed25519 key signs the prekey.** Signal signs with the
//!   X25519 identity key through XEdDSA; here the identity is a pair (X25519
//!   for agreement, Ed25519 for signatures), published and pinned together.
//! * **AES-256-GCM** is the AEAD throughout, where the Double Ratchet
//!   specification offers a choice.
//!
//! This has not had an independent security review. It should have one
//! before it protects anything that matters.

pub mod account;
pub mod bytes;
pub mod group;
pub mod ratchet;
pub mod wire;
pub mod x3dh;

/// Why something could not be opened or agreed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The ciphertext is not what was sealed, or the key is not the key.
    Tampered,
    /// A signature on a prekey does not verify: not the person it claims.
    BadSignature,
    /// A prekey the message names is not one this account has.
    UnknownPreKey,
    /// Further ahead than the ratchet will skip to.
    TooFarAhead,
    /// Not shaped like what it should be.
    Malformed,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Tampered => "could not be decrypted: wrong key, or changed on the way",
            Self::BadSignature => "a key's signature does not verify",
            Self::UnknownPreKey => "names a prekey this account does not have",
            Self::TooFarAhead => "too many messages were skipped",
            Self::Malformed => "not in the expected form",
        })
    }
}

impl std::error::Error for Error {}

/// Randomness from the operating system (or the browser).
#[must_use]
pub fn random<const N: usize>() -> [u8; N] {
    use rand_core::RngCore;
    let mut out = [0u8; N];
    rand_core::OsRng.fill_bytes(&mut out);
    out
}
