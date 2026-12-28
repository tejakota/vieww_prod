//! Bytes as text: URL-safe base64 without padding, for JSON and for serde.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;

#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// # Errors
/// [`crate::Error::Malformed`] if `text` is not base64.
pub fn decode(text: &str) -> Result<Vec<u8>, crate::Error> {
    URL_SAFE_NO_PAD.decode(text.trim()).map_err(|_| crate::Error::Malformed)
}

/// # Errors
/// [`crate::Error::Malformed`] if `text` is not exactly `N` bytes of base64.
pub fn decode_array<const N: usize>(text: &str) -> Result<[u8; N], crate::Error> {
    decode(text)?.try_into().map_err(|_| crate::Error::Malformed)
}

/// `#[serde(with = "bytes::vec")]`: a `Vec<u8>` as base64.
pub mod vec {
    use serde::{Deserialize, Deserializer, Serializer};

    // serde's `with` hands over the field as it is declared.
    #[allow(clippy::ptr_arg)]
    pub fn serialize<S: Serializer>(bytes: &Vec<u8>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        super::decode(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// `#[serde(with = "bytes::array")]`: a `[u8; N]` as base64.
pub mod array {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer, const N: usize>(bytes: &[u8; N], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<[u8; N], D::Error> {
        super::decode_array(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
