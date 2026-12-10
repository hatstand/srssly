//! The root secret sealed for one device, so an app can keep it at rest
//! without ever holding the raw bytes.
//!
//! ```text
//! 0x01 | nonce (12 bytes) | AES-256-GCM(key, root secret)
//! key = HKDF-SHA256(salt = "srssly/v4/device-seal", ikm = device secret, info = context)
//! associated data = transcript("srssly/v4/device-seal", account ID)
//! ```
//!
//! On iOS the device secret is the ECDH shared secret between a Secure
//! Enclave key and an ephemeral P-256 key, and the context is the ephemeral
//! public key. The Secure Enclave key can't leave the device, so the sealed
//! root is useless anywhere else.

use aes_gcm::aead::{Aead as _, KeyInit as _, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use super::{RootSecret, looks_random};
use crate::transcript::Transcript;
use crate::{AccountId, Error, Result, random_bytes};

const FORMAT: u8 = 1;
const LABEL: &[u8] = b"srssly/v4/device-seal";
/// The length of a sealed root: format, nonce, secret, tag.
const SEALED_LEN: usize = 1 + 12 + 32 + 16;

fn cipher(device_secret: &[u8; 32], context: &[u8]) -> Result<Aes256Gcm> {
    if !looks_random(device_secret) {
        return Err(Error::Malformed("device secret"));
    }
    let mut key = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(Some(LABEL), device_secret)
        .expand(context, key.as_mut())
        .expect("HKDF output length is valid");
    Ok(Aes256Gcm::new(&(*key).into()))
}

fn associated_data(account: &AccountId) -> Vec<u8> {
    let mut t = Transcript::new(LABEL);
    t.field(account.as_bytes());
    t.bytes().to_vec()
}

impl RootSecret {
    /// Seals this secret under `device_secret` and `context` (see the module
    /// docs), for keeping on one device.
    pub fn seal_for_device(
        &self,
        account: &AccountId,
        device_secret: &[u8; 32],
        context: &[u8],
    ) -> Result<Vec<u8>> {
        self.seal_for_device_with_nonce(account, device_secret, context, random_bytes())
    }

    fn seal_for_device_with_nonce(
        &self,
        account: &AccountId,
        device_secret: &[u8; 32],
        context: &[u8],
        nonce: [u8; 12],
    ) -> Result<Vec<u8>> {
        let payload = Payload {
            msg: self.as_bytes(),
            aad: &associated_data(account),
        };
        let sealed = cipher(device_secret, context)?
            .encrypt(&Nonce::from(nonce), payload)
            .expect("AES-GCM sealing can't fail for this length");
        Ok([&[FORMAT][..], &nonce, &sealed].concat())
    }

    /// Opens a root that [`seal_for_device`](Self::seal_for_device) sealed.
    /// Fails with `DecryptionFailed` for any other device secret, context or
    /// account. Check the result against the account's key record.
    pub fn open_device_seal(
        account: &AccountId,
        device_secret: &[u8; 32],
        context: &[u8],
        sealed: &[u8],
    ) -> Result<Self> {
        match sealed.first() {
            Some(&FORMAT) if sealed.len() == SEALED_LEN => {}
            Some(&FORMAT) => return Err(Error::Malformed("sealed root length")),
            other => {
                return Err(Error::UnsupportedVersion(
                    other.copied().unwrap_or(0).into(),
                ));
            }
        }
        let (nonce, ciphertext) = sealed[1..].split_at(12);
        let payload = Payload {
            msg: ciphertext,
            aad: &associated_data(account),
        };
        let bytes = cipher(device_secret, context)?
            .decrypt(&Nonce::try_from(nonce).expect("12 bytes"), payload)
            .map_err(|_| Error::DecryptionFailed)?;
        let mut bytes = Zeroizing::new(<[u8; 32]>::try_from(bytes.as_slice()).expect("32 bytes"));
        Self::from_bytes(&mut bytes).ok_or(Error::Malformed("root secret"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::tests::{account, assert_hex, test_root};

    fn secret(first: u8) -> [u8; 32] {
        std::array::from_fn(|i| first.wrapping_add(i as u8))
    }

    #[test]
    fn round_trips() {
        let root = test_root(1);
        let sealed = root
            .seal_for_device(&account(), &secret(5), b"ephemeral")
            .unwrap();
        assert_eq!(sealed.len(), SEALED_LEN);
        let opened =
            RootSecret::open_device_seal(&account(), &secret(5), b"ephemeral", &sealed).unwrap();
        assert!(opened == root);
    }

    #[test]
    fn opens_only_with_the_same_secret_context_and_account() {
        let sealed = test_root(1)
            .seal_for_device(&account(), &secret(5), b"ephemeral")
            .unwrap();
        let open = |a: &AccountId, s: &[u8; 32], c: &[u8]| {
            RootSecret::open_device_seal(a, s, c, &sealed)
                .err()
                .unwrap()
        };
        assert!(matches!(
            open(&account(), &secret(6), b"ephemeral"),
            Error::DecryptionFailed
        ));
        assert!(matches!(
            open(&account(), &secret(5), b"other"),
            Error::DecryptionFailed
        ));
        let other = AccountId::from_bytes([8; 16]);
        assert!(matches!(
            open(&other, &secret(5), b"ephemeral"),
            Error::DecryptionFailed
        ));
    }

    #[test]
    fn rejects_weak_secrets_and_bad_formats() {
        let root = test_root(1);
        assert!(root.seal_for_device(&account(), &[0; 32], b"").is_err());
        // A fixed nonce: with a random one, dropping the version byte leaves
        // the nonce's first byte in front, which is a valid version 1 in 256.
        let mut sealed = root
            .seal_for_device_with_nonce(&account(), &secret(5), b"", [3; 12])
            .unwrap();
        let short = RootSecret::open_device_seal(&account(), &secret(5), b"", &sealed[1..]);
        assert!(matches!(short, Err(Error::UnsupportedVersion(_))));
        sealed.push(0);
        let long = RootSecret::open_device_seal(&account(), &secret(5), b"", &sealed);
        assert!(matches!(long, Err(Error::Malformed(_))));
    }

    /// `scripts/known_answers.py` computes the same bytes independently.
    #[test]
    fn known_answer() {
        let sealed = test_root(0)
            .seal_for_device_with_nonce(&account(), &secret(0x50), b"ephemeral", [3; 12])
            .unwrap();
        assert_hex("device_seal", &sealed, DEVICE_SEAL);
    }

    const DEVICE_SEAL: &str = "01030303030303030303030303078b2399fd8b62bc9ce56fbf79a58ab824c384e9b314a4126b56793ea87ec4f484af94c7766c2ee948420c58bc1a4d4d";
}
