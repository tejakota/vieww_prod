//! What crosses between the app and the server, as JSON. Every `blob` and
//! `body` is ciphertext the server cannot read; binary travels as URL-safe
//! base64.

use serde::{Deserialize, Serialize};

use crate::account::Cost;

/// `POST /v1/accounts`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Register {
    pub username: String,
    /// Sixteen random bytes, base64: the Argon2 salt.
    pub salt: String,
    pub cost: Cost,
    /// The auth key, base64. Not the password, and not the vault key.
    pub auth: String,
}

/// `GET /v1/accounts/{username}/salt`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Salt {
    pub salt: String,
    pub cost: Cost,
}

/// `POST /v1/sessions`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Login {
    pub username: String,
    pub auth: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Token {
    pub token: String,
}

/// `GET`/`PUT /v1/vault`. On a `PUT`, `version` is the one being replaced:
/// if somebody else wrote since, the server answers 409 and nothing changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vault {
    pub version: u64,
    pub blob: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Version {
    pub version: u64,
}

/// `POST /v1/mail/{username}`: something for another account, sealed for it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Post {
    pub body: String,
}

/// One item of `GET /v1/mail`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mail {
    pub id: String,
    pub from: String,
    pub body: String,
}

/// A group, as the server holds it: who may read it, and a document it
/// cannot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub version: u64,
    pub members: Vec<String>,
    pub blob: String,
}

/// `POST /v1/groups` and `PUT /v1/groups/{id}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupWrite {
    /// On a `PUT`, the version being replaced.
    #[serde(default)]
    pub version: u64,
    pub blob: String,
}

/// `POST /v1/groups/{id}/members`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Member {
    pub username: String,
}

/// Any refusal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Refusal {
    pub error: String,
}

/// A username: three to twenty-four of `a-z`, `0-9` and `_`, lower case.
#[must_use]
pub fn valid_username(name: &str) -> bool {
    (3..=24).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_are_plain() {
        for good in ["teja", "asha_k", "a1b", "x".repeat(24).as_str()] {
            assert!(valid_username(good), "{good}");
        }
        for bad in ["", "ab", "Teja", "te ja", "teja!", "../etc", "x".repeat(25).as_str(), "téja"] {
            assert!(!valid_username(bad), "{bad}");
        }
    }
}
