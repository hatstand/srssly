//! The keyring record (`docs/sync-protocol.md`, "What clients store").
//!
//! It lives at [`RecordId::KEYRING`], sealed like any record under the
//! current epoch's data key, and holds what a device needs besides the root
//! secret: the never-rotated [`RecordIdKey`], and the data keys of earlier
//! epochs that records are still sealed under. Its content is binary so the
//! keys never pass through a string:
//!
//! ```text
//! 0x01 | record ID key (32 bytes) | (epoch (u32) | data key (32 bytes))*, epochs ascending
//! ```

use std::collections::BTreeMap;

use zeroize::Zeroizing;

use super::DataKey;
use super::envelope::{MAX_RECORD_CONTENT, sealed_epoch};
use super::record::{RecordId, RecordIdKey};
use crate::{AccountId, Error, Result};

const FORMAT: u8 = 1;
const ENTRY: usize = 4 + 32;
/// How many earlier epochs' data keys one keyring can hold. Re-seal records
/// under the current epoch and [`Keyring::forget_data_key`] before this.
pub const MAX_OLD_DATA_KEYS: usize = (MAX_RECORD_CONTENT - 1 - 32) / ENTRY;

/// The account's record ID key and earlier epochs' data keys.
#[derive(Debug)]
pub struct Keyring {
    record_id_key: RecordIdKey,
    old_data_keys: BTreeMap<u32, DataKey>,
}

impl Keyring {
    /// A new account's keyring: a fresh record ID key, no earlier epochs.
    pub fn new() -> Self {
        Self {
            record_id_key: RecordIdKey::generate(),
            old_data_keys: BTreeMap::new(),
        }
    }

    pub fn record_id_key(&self) -> &RecordIdKey {
        &self.record_id_key
    }

    /// The data key of an earlier `epoch`, if records still use it.
    pub fn old_data_key(&self, epoch: u32) -> Option<&DataKey> {
        self.old_data_keys.get(&epoch)
    }

    /// Keeps `key` after rotating away from `epoch`, so records sealed in it
    /// stay readable until they are sealed again.
    pub fn keep_data_key(&mut self, epoch: u32, key: DataKey) {
        self.old_data_keys.insert(epoch, key);
    }

    /// Drops `epoch`'s key once no record uses it.
    pub fn forget_data_key(&mut self, epoch: u32) {
        self.old_data_keys.remove(&epoch);
    }

    /// The keyring record's body, sealed with the current epoch's data key.
    pub fn seal(&self, account: &AccountId, epoch: u32, key: &DataKey) -> Result<Vec<u8>> {
        if self.old_data_keys.len() > MAX_OLD_DATA_KEYS {
            return Err(Error::LimitReached("old data keys in the keyring"));
        }
        let mut content = Zeroizing::new(Vec::with_capacity(
            1 + 32 + ENTRY * self.old_data_keys.len(),
        ));
        content.push(FORMAT);
        content.extend_from_slice(self.record_id_key.as_bytes());
        for (epoch, old) in &self.old_data_keys {
            content.extend_from_slice(&epoch.to_be_bytes());
            content.extend_from_slice(&old.0);
        }
        key.seal_record(account, &RecordId::KEYRING, epoch, &content)
    }

    /// Opens the keyring record's `body` with `key`, the data key of the epoch
    /// it was sealed in ([`sealed_epoch`]).
    pub fn open(account: &AccountId, body: &[u8], key: &DataKey) -> Result<Self> {
        sealed_epoch(body)?;
        let content = Zeroizing::new(key.open_record(account, &RecordId::KEYRING, body)?);
        let (format, rest) = content.split_first().ok_or(Error::Malformed("keyring"))?;
        if *format != FORMAT {
            return Err(Error::UnsupportedVersion((*format).into()));
        }
        if rest.len() < 32 || (rest.len() - 32) % ENTRY != 0 {
            return Err(Error::Malformed("keyring"));
        }
        let (id_key, entries) = rest.split_at(32);
        let mut old_data_keys = BTreeMap::new();
        for entry in entries.chunks_exact(ENTRY) {
            let epoch = u32::from_be_bytes(entry[..4].try_into().expect("4 bytes"));
            if old_data_keys
                .last_key_value()
                .is_some_and(|(last, _)| *last >= epoch)
            {
                return Err(Error::Malformed("keyring epochs"));
            }
            old_data_keys.insert(epoch, DataKey(entry[4..].try_into().expect("32 bytes")));
        }
        Ok(Self {
            record_id_key: RecordIdKey::from_bytes(id_key.try_into().expect("32 bytes")),
            old_data_keys,
        })
    }
}

impl Default for Keyring {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::tests::{account, test_root};

    fn data_key(first: u8) -> DataKey {
        test_root(first).derive(&account()).data_key
    }

    #[test]
    fn round_trips_with_old_keys() {
        let mut keyring = Keyring::new();
        keyring.keep_data_key(0, data_key(1));
        keyring.keep_data_key(1, data_key(2));
        let body = keyring.seal(&account(), 2, &data_key(3)).unwrap();
        assert_eq!(sealed_epoch(&body), Ok(2));
        let opened = Keyring::open(&account(), &body, &data_key(3)).unwrap();
        assert_eq!(
            opened.record_id_key().record_id("a"),
            keyring.record_id_key().record_id("a")
        );
        // The old keys still open what they sealed.
        let sealed = data_key(1)
            .seal_record(&account(), &RecordId::KEYRING, 0, b"x")
            .unwrap();
        let old = opened.old_data_key(0).unwrap();
        assert_eq!(
            old.open_record(&account(), &RecordId::KEYRING, &sealed)
                .unwrap(),
            b"x"
        );
        assert!(opened.old_data_key(1).is_some());
        assert!(opened.old_data_key(2).is_none());
    }

    #[test]
    fn forgetting_drops_a_key() {
        let mut keyring = Keyring::new();
        keyring.keep_data_key(0, data_key(1));
        keyring.forget_data_key(0);
        let body = keyring.seal(&account(), 1, &data_key(2)).unwrap();
        assert!(
            Keyring::open(&account(), &body, &data_key(2))
                .unwrap()
                .old_data_key(0)
                .is_none()
        );
    }

    #[test]
    fn opening_needs_the_right_key_and_account() {
        let body = Keyring::new().seal(&account(), 0, &data_key(1)).unwrap();
        assert_eq!(
            Keyring::open(&account(), &body, &data_key(2)).unwrap_err(),
            Error::DecryptionFailed
        );
        let other = AccountId::from_bytes([8; 16]);
        assert_eq!(
            Keyring::open(&other, &body, &data_key(1)).unwrap_err(),
            Error::DecryptionFailed
        );
    }

    #[test]
    fn holds_up_to_the_limit() {
        let mut keyring = Keyring::new();
        for epoch in 0..MAX_OLD_DATA_KEYS as u32 {
            keyring.keep_data_key(epoch, data_key(1));
        }
        let body = keyring.seal(&account(), 500, &data_key(2)).unwrap();
        assert_eq!(body.len(), 4096);
        keyring.keep_data_key(499, data_key(1));
        assert_eq!(
            keyring.seal(&account(), 500, &data_key(2)).unwrap_err(),
            Error::LimitReached("old data keys in the keyring")
        );
    }

    #[test]
    fn rejects_malformed_content() {
        let key = data_key(1);
        let seal = |content: &[u8]| {
            key.seal_record(&account(), &RecordId::KEYRING, 0, content)
                .unwrap()
        };
        let open = |content: &[u8]| Keyring::open(&account(), &seal(content), &key).unwrap_err();
        assert_eq!(open(&[]), Error::Malformed("keyring"));
        assert_eq!(open(&[2; 33]), Error::UnsupportedVersion(2));
        assert_eq!(open(&[1; 32]), Error::Malformed("keyring"));
        let mut descending = vec![1; 33];
        descending.extend_from_slice(&[0, 0, 0, 2]);
        descending.extend_from_slice(&[0; 32]);
        descending.extend_from_slice(&[0, 0, 0, 1]);
        descending.extend_from_slice(&[0; 32]);
        assert_eq!(open(&descending), Error::Malformed("keyring epochs"));
    }
}
