//! Sync record IDs (`docs/sync-protocol.md`, "What clients store").
//!
//! The relay sees only `HMAC-SHA256(recordIdKey, recordName)`, so it can't
//! tell which feed or article a record belongs to. The key is random, made
//! when the account is created and kept in the keyring record; it is never
//! rotated, so IDs stay the same across rotations.

use std::fmt;

use hmac::{Hmac, KeyInit, Mac as _};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::{b64, random_bytes};

/// The key that turns record names into [`RecordId`]s. Its bytes can't be
/// read outside the `keys` module (the keyring seals them), and it is wiped
/// when dropped.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct RecordIdKey([u8; 32]);

impl RecordIdKey {
    /// A new random key, for a new account.
    pub fn generate() -> Self {
        Self(random_bytes())
    }

    /// For the keyring, which stores the key sealed.
    #[allow(dead_code)] // Used by the keyring in the next change.
    pub(crate) fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[allow(dead_code)] // Used by the keyring in the next change.
    pub(crate) fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The ID the relay stores the record named `name` under, e.g. a
    /// subscription's UUID or an article state's `<subscription>:<hash>`.
    pub fn record_id(&self, name: &str) -> RecordId {
        let mut mac =
            <Hmac<Sha256> as KeyInit>::new_from_slice(&self.0).expect("HMAC takes any key length");
        mac.update(name.as_bytes());
        RecordId(mac.finalize().into_bytes().into())
    }
}

impl fmt::Debug for RecordIdKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecordIdKey(..)")
    }
}

/// A record's ID at the relay: 32 bytes, base64url in JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RecordId(#[serde(with = "b64")] [u8; 32]);

impl RecordId {
    /// The keyring's ID: 32 zero bytes, which no HMAC output will be in practice.
    pub const KEYRING: Self = Self([0; 32]);

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::tests::assert_hex;

    fn key(first: u8) -> RecordIdKey {
        RecordIdKey(std::array::from_fn(|i| first.wrapping_add(i as u8)))
    }

    #[test]
    fn record_id_matches_the_python_reference() {
        // scripts/known_answers.py: record_id
        assert_hex(
            "record_id",
            key(1)
                .record_id("0b1a3f3e-2b0c-5d8e-9f10-6c2a1b3c4d5e")
                .as_bytes(),
            "8b9473eea2e82e338a8f673c590a4816849d722f0852c1bb05d84521d7b3905b",
        );
    }

    #[test]
    fn record_id_depends_on_key_and_name() {
        let id = key(1).record_id("a");
        assert_eq!(id, key(1).record_id("a"));
        assert_ne!(id, key(2).record_id("a"));
        assert_ne!(id, key(1).record_id("b"));
    }

    #[test]
    fn generated_keys_differ() {
        assert_ne!(
            RecordIdKey::generate().record_id("a"),
            RecordIdKey::generate().record_id("a")
        );
    }

    #[test]
    fn debug_hides_the_key() {
        assert_eq!(format!("{:?}", key(1)), "RecordIdKey(..)");
    }

    #[test]
    fn ids_are_base64url_in_json() {
        let json = serde_json::to_string(&RecordId::KEYRING).unwrap();
        assert_eq!(json, "\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\"");
        assert_eq!(
            serde_json::from_str::<RecordId>(&json).unwrap(),
            RecordId::KEYRING
        );
    }
}
