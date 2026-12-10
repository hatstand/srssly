//! Sealing and opening sync records (`docs/sync-protocol.md`, "What
//! clients store"). The keys stay inside WebAssembly: JavaScript gets record
//! IDs and sealed bodies.

use srssly_keys::{AccountId, DataKey, Keyring, RecordId, sealed_epoch};
use wasm_bindgen::prelude::*;

use crate::{KeysError, Session};

/// The account's record keys for its current epoch: the data key and the
/// keyring (record ID key, earlier epochs' data keys).
#[wasm_bindgen]
pub struct RecordKeys {
    account: AccountId,
    epoch: u32,
    data_key: DataKey,
    keyring: Keyring,
}

/// A record ready for `POST /v1/records`.
#[wasm_bindgen(getter_with_clone)]
pub struct SealedRecord {
    pub id: Vec<u8>,
    pub body: Vec<u8>,
}

/// The ID of the keyring record, 32 zero bytes.
#[wasm_bindgen(js_name = keyringRecordId)]
pub fn keyring_record_id() -> Vec<u8> {
    RecordId::KEYRING.as_bytes().to_vec()
}

#[wasm_bindgen]
impl Session {
    /// Record keys from the keyring record's body, fetched from the relay.
    /// A keyring from another epoch fails with `stale_keyring`: rotation
    /// writes the keyring first, so fetch the key record and unlock again.
    #[wasm_bindgen(js_name = openRecordKeys)]
    pub fn open_record_keys(&self, keyring_body: &[u8]) -> Result<RecordKeys, KeysError> {
        if sealed_epoch(keyring_body)? != self.epoch {
            return Err(KeysError {
                code: "stale_keyring".into(),
                message: "the keyring is from another epoch".into(),
            });
        }
        let data_key = self.root.derive(&self.account).data_key;
        let keyring = Keyring::open(&self.account, keyring_body, &data_key)?;
        Ok(RecordKeys {
            account: self.account,
            epoch: self.epoch,
            data_key,
            keyring,
        })
    }
}

#[wasm_bindgen]
impl RecordKeys {
    /// The relay's ID for the record named `name`.
    #[wasm_bindgen(js_name = recordId)]
    pub fn record_id(&self, name: &str) -> Vec<u8> {
        self.keyring
            .record_id_key()
            .record_id(name)
            .as_bytes()
            .to_vec()
    }

    /// Seals `content` (at most 4059 bytes) as record `name`.
    pub fn seal(&self, name: &str, content: &[u8]) -> Result<SealedRecord, KeysError> {
        let id = self.keyring.record_id_key().record_id(name);
        let body = self
            .data_key
            .seal_record(&self.account, &id, self.epoch, content)?;
        Ok(SealedRecord {
            id: id.as_bytes().to_vec(),
            body,
        })
    }

    /// Opens record `id`'s body with the key of the epoch it was sealed in.
    pub fn open(&self, id: &[u8], body: &[u8]) -> Result<Vec<u8>, KeysError> {
        let id = <[u8; 32]>::try_from(id).map_err(|_| KeysError::malformed("record ID"))?;
        let id = RecordId::from_bytes(id);
        let key = match sealed_epoch(body)? {
            epoch if epoch == self.epoch => &self.data_key,
            epoch => self
                .keyring
                .old_data_key(epoch)
                .ok_or(srssly_keys::Error::DecryptionFailed)?,
        };
        Ok(key.open_record(&self.account, &id, body)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::tests::{account, prf_bytes};
    use crate::unlock_with_passkey;

    /// A session and the keyring the iPhone uploaded when it made the account.
    fn session_and_keyring() -> (Session, Vec<u8>) {
        let (_, json) = account();
        let session = unlock_with_passkey(&json, b"cred", prf_bytes(1)).unwrap();
        let data_key = session.root.derive(&session.account).data_key;
        let keyring = Keyring::new()
            .seal(&session.account, session.epoch, &data_key)
            .unwrap();
        (session, keyring)
    }

    #[test]
    fn records_round_trip() {
        let (session, keyring) = session_and_keyring();
        let keys = session.open_record_keys(&keyring).unwrap();
        let sealed = keys.seal("sub-1", b"{\"title\":\"xkcd\"}").unwrap();
        assert_eq!(sealed.id, keys.record_id("sub-1"));
        assert_eq!(sealed.body.len(), 256);
        let again = session.open_record_keys(&keyring).unwrap();
        assert_eq!(
            again.open(&sealed.id, &sealed.body).unwrap(),
            b"{\"title\":\"xkcd\"}"
        );
        // A body moved to another record doesn't open.
        let moved = keys.open(&keys.record_id("sub-2"), &sealed.body);
        assert_eq!(moved.err().unwrap().code, "decryption_failed");
        assert_eq!(
            keys.open(&[0; 31], &sealed.body).err().unwrap().code,
            "malformed"
        );
    }

    #[test]
    fn another_accounts_keyring_is_refused() {
        let (session, _) = session_and_keyring();
        let (_, theirs) = session_and_keyring();
        let err = session.open_record_keys(&theirs).err().unwrap();
        assert_eq!(err.code, "decryption_failed");
        assert_eq!(keyring_record_id(), vec![0; 32]);
    }
}
