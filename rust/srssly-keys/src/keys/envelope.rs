//! Sealed sync record bodies (`docs/sync-protocol.md`, "Envelope").
//!
//! ```text
//! 0x01 | epoch (u32) | nonce (12 bytes) | AES-256-GCM(data key of that epoch, padded plaintext)
//! ```
//!
//! The associated data is the transcript `"srssly/v4/record-body"`, account
//! ID, record ID, epoch, so the relay can't move a body to another record,
//! account or epoch. The padded plaintext is the content's length (u32) then
//! the content then zeros, so every body is 256, 1024 or 4096 bytes and the
//! relay learns only that coarse size.

use aes_gcm::aead::{Aead as _, KeyInit as _, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use zeroize::Zeroizing;

use super::DataKey;
use super::record::RecordId;
use crate::transcript::Transcript;
use crate::{AccountId, Error, Result, random_bytes};

const FORMAT: u8 = 1;
const HEADER: usize = 1 + 4 + 12;
const TAG: usize = 16;
/// The body sizes the relay accepts.
pub const RECORD_BODY_SIZES: [usize; 3] = [256, 1024, 4096];
/// The most content one record can hold.
pub const MAX_RECORD_CONTENT: usize = 4096 - HEADER - TAG - 4;

/// The epoch a sealed body says it was sealed in, so the caller can pick that
/// epoch's data key. Checked again when the body is opened.
pub fn sealed_epoch(body: &[u8]) -> Result<u32> {
    match body {
        [FORMAT, e0, e1, e2, e3, ..] if RECORD_BODY_SIZES.contains(&body.len()) => {
            Ok(u32::from_be_bytes([*e0, *e1, *e2, *e3]))
        }
        [FORMAT, ..] => Err(Error::Malformed("record body size")),
        _ => Err(Error::UnsupportedVersion(
            body.first().copied().unwrap_or(0).into(),
        )),
    }
}

fn associated_data(account: &AccountId, id: &RecordId, epoch: u32) -> Vec<u8> {
    let mut t = Transcript::new(b"srssly/v4/record-body");
    t.field(account.as_bytes())
        .field(id.as_bytes())
        .field(&epoch.to_be_bytes());
    t.bytes().to_vec()
}

impl DataKey {
    /// Seals `content` as the body of record `id`, with this key as `epoch`'s.
    pub fn seal_record(
        &self,
        account: &AccountId,
        id: &RecordId,
        epoch: u32,
        content: &[u8],
    ) -> Result<Vec<u8>> {
        self.seal_record_with_nonce(account, id, epoch, content, random_bytes())
    }

    fn seal_record_with_nonce(
        &self,
        account: &AccountId,
        id: &RecordId,
        epoch: u32,
        content: &[u8],
        nonce: [u8; 12],
    ) -> Result<Vec<u8>> {
        let size = RECORD_BODY_SIZES
            .into_iter()
            .find(|size| content.len() + HEADER + TAG + 4 <= *size)
            .ok_or(Error::LimitReached("record content size"))?;
        let mut padded = Zeroizing::new(vec![0u8; size - HEADER - TAG]);
        let len = u32::try_from(content.len()).expect("content fits in a record");
        padded[..4].copy_from_slice(&len.to_be_bytes());
        padded[4..4 + content.len()].copy_from_slice(content);
        let aad = associated_data(account, id, epoch);
        let sealed = Aes256Gcm::new(&self.0.into())
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: &padded,
                    aad: &aad,
                },
            )
            .expect("AES-GCM sealing can't fail for this length");
        let mut body = Vec::with_capacity(size);
        body.push(FORMAT);
        body.extend_from_slice(&epoch.to_be_bytes());
        body.extend_from_slice(&nonce);
        body.extend_from_slice(&sealed);
        Ok(body)
    }

    /// Opens a body this key sealed for record `id`. Fails with
    /// `DecryptionFailed` for any other key, record, account or epoch.
    pub fn open_record(&self, account: &AccountId, id: &RecordId, body: &[u8]) -> Result<Vec<u8>> {
        let epoch = sealed_epoch(body)?;
        let (nonce, sealed) = body[5..].split_at(12);
        let aad = associated_data(account, id, epoch);
        let padded = Zeroizing::new(
            Aes256Gcm::new(&self.0.into())
                .decrypt(
                    &Nonce::try_from(nonce).expect("12 bytes"),
                    Payload {
                        msg: sealed,
                        aad: &aad,
                    },
                )
                .map_err(|_| Error::DecryptionFailed)?,
        );
        let len = u32::from_be_bytes(padded[..4].try_into().expect("4 bytes")) as usize;
        let content = padded
            .get(4..4 + len)
            .ok_or(Error::Malformed("record padding"))?;
        Ok(content.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::tests::{account, assert_hex, test_root};

    fn id(byte: u8) -> RecordId {
        RecordId::from_bytes([byte; 32])
    }

    #[test]
    fn round_trips_and_pads_to_the_three_sizes() {
        let key = test_root(1).derive(&account()).data_key;
        for (len, size) in [
            (0, 256),
            (219, 256),
            (220, 1024),
            (987, 1024),
            (988, 4096),
            (MAX_RECORD_CONTENT, 4096),
        ] {
            let content = vec![b'x'; len];
            let body = key.seal_record(&account(), &id(1), 3, &content).unwrap();
            assert_eq!(body.len(), size, "{len} bytes");
            assert_eq!(sealed_epoch(&body), Ok(3));
            assert_eq!(key.open_record(&account(), &id(1), &body).unwrap(), content);
        }
        assert_eq!(
            key.seal_record(&account(), &id(1), 3, &[0; MAX_RECORD_CONTENT + 1]),
            Err(Error::LimitReached("record content size"))
        );
    }

    #[test]
    fn opening_fails_for_another_key_record_account_or_epoch() {
        let key = test_root(1).derive(&account()).data_key;
        let body = key.seal_record(&account(), &id(1), 0, b"{}").unwrap();
        let other_key = test_root(2).derive(&account()).data_key;
        assert_eq!(
            other_key.open_record(&account(), &id(1), &body),
            Err(Error::DecryptionFailed)
        );
        assert_eq!(
            key.open_record(&account(), &id(2), &body),
            Err(Error::DecryptionFailed)
        );
        let other_account = AccountId::from_bytes([8; 16]);
        assert_eq!(
            key.open_record(&other_account, &id(1), &body),
            Err(Error::DecryptionFailed)
        );
        let mut moved = body.clone();
        moved[4] = 1;
        assert_eq!(
            key.open_record(&account(), &id(1), &moved),
            Err(Error::DecryptionFailed)
        );
    }

    #[test]
    fn rejects_unknown_formats_and_sizes() {
        assert_eq!(sealed_epoch(&[2; 256]), Err(Error::UnsupportedVersion(2)));
        assert_eq!(sealed_epoch(&[]), Err(Error::UnsupportedVersion(0)));
        assert_eq!(
            sealed_epoch(&[1; 255]),
            Err(Error::Malformed("record body size"))
        );
    }

    #[test]
    fn matches_the_python_reference() {
        // scripts/known_answers.py: record_body
        let key = test_root(0).derive(&account()).data_key;
        let body = key
            .seal_record_with_nonce(&account(), &id(9), 2, b"{\"isRead\":true}", [4; 12])
            .unwrap();
        assert_hex(
            "record_body",
            &body,
            "01000000020404040404040404040404046a6d9510ca21d3ccf1ccd74fac52c5da165d227d8f468549d836dc3425d5063285d4f58a370897e056e599ae529cf6b992ee3f2f79dc0a28a6e3b250a3b6e5ba9dcd263be4b3e9a3425e725cd1a4f75b6ed29e539b79344226c059645e3c5ea1d978dfeb17ee5886c22a5c22166ce90bebc5427d9671fdaf130b9287aecde1e43ae21cf04ba2833e003d90e81aecca7e5f5c59e63361a454ddcca14c7b6c0392a3dbeab3ce88623d271105bfe3cff4a705e451c93e8d9b9f6bbb04508ae21458a92ede7ed2739b49c8bc63e12020fb575a92e7a50fe5c8f9ab89a651f72887a6081c41d10d60f9bc204b1d90809c45",
        );
    }
}
