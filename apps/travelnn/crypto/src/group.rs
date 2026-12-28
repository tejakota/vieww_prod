//! A group's shared secret: Signal's sender keys, shaped for plans.
//!
//! A group is a document (who is in it, when each is free, the trips it is
//! planning) that every member reads and writes. It is encrypted under one
//! group secret. The secret reaches each member inside a message on their
//! own ratchet ([`crate::ratchet`]), so the server that stores the document
//! and passes the messages can read neither.
//!
//! When somebody leaves or is removed, the secret is replaced (a new
//! *epoch*) and handed to those who remain: what is written afterwards the
//! one who left cannot read.

use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::{account, bytes, random, Error};

/// One epoch of a group's secret.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupKey {
    pub epoch: u32,
    #[serde(with = "bytes::array")]
    secret: [u8; 32],
}

impl std::fmt::Debug for GroupKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GroupKey(epoch {})", self.epoch)
    }
}

impl GroupKey {
    /// A new group's first secret.
    #[must_use]
    pub fn generate() -> Self {
        Self { epoch: 0, secret: random() }
    }

    /// The secret that replaces this one. Unrelated to it: knowing an old
    /// secret says nothing about the next.
    #[must_use]
    pub fn replaced(&self) -> Self {
        Self { epoch: self.epoch + 1, secret: random() }
    }

    fn document_key(&self) -> [u8; 32] {
        let mut key = [0u8; 32];
        let _ = Hkdf::<Sha256>::new(None, &self.secret).expand(b"travelnn/group/document/1", &mut key);
        key
    }

    fn context(group: &str, epoch: u32) -> Vec<u8> {
        let mut context = b"travelnn/group/".to_vec();
        context.extend_from_slice(group.as_bytes());
        context.extend_from_slice(&epoch.to_be_bytes());
        context
    }

    /// Encrypt the group's document. The epoch leads the result in the
    /// clear, so a member knows which secret opens it.
    #[must_use]
    pub fn seal(&self, group: &str, document: &[u8]) -> Vec<u8> {
        let mut out = self.epoch.to_be_bytes().to_vec();
        out.extend_from_slice(&account::seal(&self.document_key(), &Self::context(group, self.epoch), document));
        out
    }

    /// The epoch a sealed document was written under.
    #[must_use]
    pub fn epoch_of(sealed: &[u8]) -> Option<u32> {
        sealed.get(..4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes)
    }

    /// Decrypt the group's document.
    ///
    /// # Errors
    /// [`Error::Tampered`] if this is not the secret (or the group, or the
    /// epoch) it was sealed under.
    pub fn open(&self, group: &str, sealed: &[u8]) -> Result<Vec<u8>, Error> {
        if Self::epoch_of(sealed) != Some(self.epoch) {
            return Err(Error::Tampered);
        }
        account::open(&self.document_key(), &Self::context(group, self.epoch), &sealed[4..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_read_the_document_and_nobody_else_does() {
        let key = GroupKey::generate();
        let sealed = key.seal("goa-2027", b"{\"trips\":[]}");
        assert_eq!(key.open("goa-2027", &sealed).unwrap(), b"{\"trips\":[]}");
        assert_eq!(GroupKey::epoch_of(&sealed), Some(0));
        assert_eq!(GroupKey::generate().open("goa-2027", &sealed), Err(Error::Tampered), "another group's secret");
        assert_eq!(key.open("leh-2027", &sealed), Err(Error::Tampered), "moved to another group");
        assert!(!sealed.windows(5).any(|w| w == b"trips"));
    }

    #[test]
    fn somebody_who_left_cannot_read_what_comes_after() {
        let old = GroupKey::generate();
        let new = old.replaced();
        assert_eq!(new.epoch, 1);
        let later = new.seal("goa-2027", b"new plans");
        assert_eq!(old.open("goa-2027", &later), Err(Error::Tampered));
        assert_eq!(new.open("goa-2027", &later).unwrap(), b"new plans");
        // And the key survives a member's vault.
        let back: GroupKey = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
        assert_eq!(back, new);
    }
}
