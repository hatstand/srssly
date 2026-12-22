//! Sealing and opening sync records (`docs/sync-protocol.md`, "What
//! clients store"). The keys never leave Rust: Swift gets record IDs and
//! sealed bodies.

use std::sync::Arc;

use srssly_keys::{AccountId, DataKey, Keyring, RecordId, sealed_epoch};

use crate::{KeysError, Session};

/// The account's record keys for its current epoch: the data key and the
/// keyring (record ID key, earlier epochs' data keys).
#[derive(uniffi::Object)]
pub struct RecordKeys {
    account: AccountId,
    epoch: u32,
    data_key: DataKey,
    keyring: Keyring,
}

/// A record ready for `POST /v1/records`.
#[derive(uniffi::Record)]
pub struct SealedRecord {
    pub id: Vec<u8>,
    pub body: Vec<u8>,
}

/// The ID of the keyring record, 32 zero bytes.
#[uniffi::export]
pub fn keyring_record_id() -> Vec<u8> {
    RecordId::KEYRING.as_bytes().to_vec()
}

#[uniffi::export]
impl Session {
    /// A new account's record keys, with a fresh keyring to upload.
    pub fn create_record_keys(&self) -> Arc<RecordKeys> {
        self.record_keys(Keyring::new())
    }

    /// Record keys from the keyring record's body, fetched from the relay.
    pub fn open_record_keys(&self, keyring_body: Vec<u8>) -> Result<Arc<RecordKeys>, KeysError> {
        if sealed_epoch(&keyring_body)? != self.epoch {
            // Rotation writes the keyring first, so an older one means this
            // session's key record is out of date: fetch it and unlock again.
            return Err(KeysError::Failed {
                code: "stale_keyring".into(),
                message: "the keyring is from another epoch".into(),
            });
        }
        let data_key = self.root.derive(&self.account).data_key;
        Ok(self.record_keys(Keyring::open(&self.account, &keyring_body, &data_key)?))
    }
}

impl Session {
    fn record_keys(&self, keyring: Keyring) -> Arc<RecordKeys> {
        Arc::new(RecordKeys {
            account: self.account,
            epoch: self.epoch,
            data_key: self.root.derive(&self.account).data_key,
            keyring,
        })
    }
}

fn record_id(bytes: Vec<u8>) -> Result<RecordId, KeysError> {
    let bytes = <[u8; 32]>::try_from(bytes).map_err(|_| KeysError::malformed("record ID"))?;
    Ok(RecordId::from_bytes(bytes))
}

#[uniffi::export]
impl RecordKeys {
    /// The keyring record's body, sealed under the current epoch.
    pub fn keyring_body(&self) -> Result<Vec<u8>, KeysError> {
        Ok(self
            .keyring
            .seal(&self.account, self.epoch, &self.data_key)?)
    }

    /// The relay's ID for the record named `name`.
    pub fn record_id(&self, name: String) -> Vec<u8> {
        self.keyring
            .record_id_key()
            .record_id(&name)
            .as_bytes()
            .to_vec()
    }

    /// Seals `content` (at most 4059 bytes) as record `name`.
    pub fn seal(&self, name: String, content: Vec<u8>) -> Result<SealedRecord, KeysError> {
        let id = self.keyring.record_id_key().record_id(&name);
        let body = self
            .data_key
            .seal_record(&self.account, &id, self.epoch, &content)?;
        Ok(SealedRecord {
            id: id.as_bytes().to_vec(),
            body,
        })
    }

    /// Opens record `id`'s body with the key of the epoch it was sealed in.
    pub fn open(&self, id: Vec<u8>, body: Vec<u8>) -> Result<Vec<u8>, KeysError> {
        let id = record_id(id)?;
        let epoch = sealed_epoch(&body)?;
        let key = if epoch == self.epoch {
            &self.data_key
        } else {
            self.keyring
                .old_data_key(epoch)
                .ok_or(srssly_keys::Error::DecryptionFailed)?
        };
        Ok(key.open_record(&self.account, &id, &body)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create_account;

    fn session() -> Arc<Session> {
        create_account(b"cred".to_vec(), (1..=32).collect(), "x".into())
            .unwrap()
            .session
    }

    #[test]
    fn records_round_trip_through_the_uploaded_keyring() {
        let session = session();
        let keys = session.create_record_keys();
        let sealed = keys
            .seal("sub-1".into(), b"{\"title\":\"xkcd\"}".to_vec())
            .unwrap();
        assert_eq!(sealed.id, keys.record_id("sub-1".into()));
        assert_eq!(sealed.body.len(), 256);
        // Another device: same session, keyring fetched from the relay.
        let other = session
            .open_record_keys(keys.keyring_body().unwrap())
            .unwrap();
        assert_eq!(other.record_id("sub-1".into()), sealed.id);
        assert_eq!(
            other.open(sealed.id, sealed.body).unwrap(),
            b"{\"title\":\"xkcd\"}"
        );
    }

    #[test]
    fn a_body_moved_to_another_record_fails() {
        let keys = session().create_record_keys();
        let sealed = keys.seal("a".into(), b"x".to_vec()).unwrap();
        let err = keys
            .open(keys.record_id("b".into()), sealed.body)
            .err()
            .unwrap();
        assert!(matches!(err, KeysError::Failed { code, .. } if code == "decryption_failed"));
    }

    #[test]
    fn another_accounts_keyring_is_refused() {
        let keyring = session().create_record_keys().keyring_body().unwrap();
        let err = session().open_record_keys(keyring).err().unwrap();
        assert!(matches!(err, KeysError::Failed { code, .. } if code == "decryption_failed"));
    }

    #[test]
    fn the_keyring_id_is_zero() {
        assert_eq!(keyring_record_id(), vec![0; 32]);
    }
}
