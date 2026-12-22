//! An unlocked account: its ID and root secret. The app gets one by creating
//! an account with a passkey, unlocking with a passkey, or opening the sealed
//! root it kept in the Keychain, and uses it to sign requests and seal
//! records. The raw root secret never crosses into Swift.

use std::sync::Arc;

use srssly_keys::{AccountId, AccountKeys, PRF_INPUT, PrfOutput, RootSecret};
use zeroize::{Zeroize as _, Zeroizing};

use crate::KeysError;

#[derive(uniffi::Object)]
pub struct Session {
    pub(crate) account: AccountId,
    pub(crate) epoch: u32,
    pub(crate) root: RootSecret,
}

/// A new account: the key record to upload, and the session that made it.
#[derive(uniffi::Record)]
pub struct NewAccount {
    pub keys_json: String,
    pub session: Arc<Session>,
}

/// The input to pass to the passkey's PRF extension, for creating an account
/// and for every unlock.
#[uniffi::export]
pub fn prf_input() -> Vec<u8> {
    PRF_INPUT.to_vec()
}

/// Wipes `bytes` and returns them as a fixed array, or `None` at the wrong length.
fn take_32(mut bytes: Vec<u8>) -> Option<[u8; 32]> {
    let array = <[u8; 32]>::try_from(bytes.as_slice()).ok();
    bytes.zeroize();
    array
}

fn prf(bytes: Vec<u8>) -> Result<PrfOutput, KeysError> {
    take_32(bytes)
        .and_then(|mut b| PrfOutput::from_bytes(&mut b))
        .ok_or_else(|| KeysError::malformed("PRF output"))
}

/// Creates an account with a new root secret, registered to the passkey whose
/// credential ID and PRF output are given.
#[uniffi::export]
pub fn create_account(
    credential_id: Vec<u8>,
    prf_output: Vec<u8>,
    label: String,
) -> Result<NewAccount, KeysError> {
    let (keys, root) = AccountKeys::create_with_prf(&credential_id, &prf(prf_output)?, &label)?;
    let session = Session {
        account: keys.account_id,
        epoch: keys.epoch,
        root,
    };
    Ok(NewAccount {
        keys_json: keys.to_json(),
        session: Arc::new(session),
    })
}

/// Unlocks the account in `keys_json` (fetched from the relay) with a passkey.
#[uniffi::export]
pub fn unlock_with_passkey(
    keys_json: String,
    credential_id: Vec<u8>,
    prf_output: Vec<u8>,
) -> Result<Arc<Session>, KeysError> {
    let keys = AccountKeys::from_json(&keys_json)?;
    let root = keys.unlock_with_prf(&credential_id, &prf(prf_output)?)?;
    keys.verify(&root)?;
    Ok(Arc::new(Session {
        account: keys.account_id,
        epoch: keys.epoch,
        root,
    }))
}

/// A session from the root the app sealed with [`Session::seal_for_device`]
/// and kept in the Keychain, checked against the account's current key record.
#[uniffi::export]
pub fn session_from_device_seal(
    keys_json: String,
    sealed_root: Vec<u8>,
    device_secret: Vec<u8>,
    context: Vec<u8>,
) -> Result<Arc<Session>, KeysError> {
    let keys = AccountKeys::from_json(&keys_json)?;
    let secret = device_secret_bytes(device_secret)?;
    let root = RootSecret::open_device_seal(&keys.account_id, &secret, &context, &sealed_root)?;
    keys.verify(&root)?;
    Ok(Arc::new(Session {
        account: keys.account_id,
        epoch: keys.epoch,
        root,
    }))
}

fn device_secret_bytes(bytes: Vec<u8>) -> Result<Zeroizing<[u8; 32]>, KeysError> {
    take_32(bytes)
        .map(Zeroizing::new)
        .ok_or_else(|| KeysError::malformed("device secret"))
}

#[uniffi::export]
impl Session {
    pub fn account_id(&self) -> Vec<u8> {
        self.account.as_bytes().to_vec()
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    /// The root secret sealed for this device, to keep in the Keychain.
    /// `device_secret` is the ECDH shared secret between the app's Secure
    /// Enclave key and an ephemeral key whose public key is `context`.
    pub fn seal_for_device(
        &self,
        device_secret: Vec<u8>,
        context: Vec<u8>,
    ) -> Result<Vec<u8>, KeysError> {
        let secret = device_secret_bytes(device_secret)?;
        Ok(self
            .root
            .seal_for_device(&self.account, &secret, &context)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prf_bytes(first: u8) -> Vec<u8> {
        (0..32).map(|i| first.wrapping_add(i)).collect()
    }

    fn code(e: KeysError) -> String {
        let KeysError::Failed { code, .. } = e;
        code
    }

    #[test]
    fn a_new_account_unlocks_with_its_passkey() {
        let new = create_account(b"cred".to_vec(), prf_bytes(1), "iPhone".into()).unwrap();
        let unlocked =
            unlock_with_passkey(new.keys_json.clone(), b"cred".to_vec(), prf_bytes(1)).unwrap();
        assert_eq!(unlocked.account_id(), new.session.account_id());
        assert_eq!(unlocked.epoch(), 0);
        // Same root: what one seals, the other's account opens.
        let sealed = unlocked
            .seal_for_device(prf_bytes(5), b"e".to_vec())
            .unwrap();
        session_from_device_seal(new.keys_json, sealed, prf_bytes(5), b"e".to_vec()).unwrap();
    }

    #[test]
    fn unlocking_needs_the_right_passkey() {
        let new = create_account(b"cred".to_vec(), prf_bytes(1), "iPhone".into()).unwrap();
        let wrong = unlock_with_passkey(new.keys_json.clone(), b"cred".to_vec(), prf_bytes(2));
        assert!(wrong.is_err());
        let unknown = unlock_with_passkey(new.keys_json, b"other".to_vec(), prf_bytes(1));
        assert_eq!(code(unknown.err().unwrap()), "unknown_passkey");
    }

    #[test]
    fn the_sealed_root_restores_the_session() {
        let new = create_account(b"cred".to_vec(), prf_bytes(1), "iPhone".into()).unwrap();
        let sealed = new
            .session
            .seal_for_device(prf_bytes(5), b"e".to_vec())
            .unwrap();
        let restored = session_from_device_seal(
            new.keys_json.clone(),
            sealed.clone(),
            prf_bytes(5),
            b"e".to_vec(),
        )
        .unwrap();
        assert_eq!(restored.account_id(), new.session.account_id());
        let wrong =
            session_from_device_seal(new.keys_json.clone(), sealed, prf_bytes(6), b"e".to_vec());
        assert_eq!(code(wrong.err().unwrap()), "decryption_failed");
        // A root sealed for another account's ID doesn't open here.
        let other = create_account(b"cred".to_vec(), prf_bytes(1), "iPhone".into()).unwrap();
        let theirs = other
            .session
            .seal_for_device(prf_bytes(5), b"e".to_vec())
            .unwrap();
        let mismatch = session_from_device_seal(new.keys_json, theirs, prf_bytes(5), b"e".to_vec());
        assert_eq!(code(mismatch.err().unwrap()), "decryption_failed");
    }

    #[test]
    fn refuses_wrong_lengths_and_weak_secrets() {
        let short = create_account(b"cred".to_vec(), vec![1; 31], "x".into());
        assert_eq!(code(short.err().unwrap()), "malformed");
        let new = create_account(b"cred".to_vec(), prf_bytes(1), "x".into()).unwrap();
        let zeros = new.session.seal_for_device(vec![0; 32], vec![]);
        assert_eq!(code(zeros.err().unwrap()), "malformed");
        let short = new
            .session
            .seal_for_device(prf_bytes(5)[..31].to_vec(), vec![]);
        assert_eq!(code(short.err().unwrap()), "malformed");
    }

    #[test]
    fn the_prf_input_is_the_core_constant() {
        assert_eq!(prf_input(), b"srssly/v1/passkey-prf");
    }
}
