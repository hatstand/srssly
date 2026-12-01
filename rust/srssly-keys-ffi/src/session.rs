//! An unlocked account: its ID and root secret. The app gets one by creating
//! an account with a passkey, unlocking with a passkey, or loading the root
//! secret it kept in the Keychain, and uses it to sign requests and seal
//! records.

use std::sync::Arc;

use srssly_keys::{AccountId, AccountKeys, PRF_INPUT, PrfOutput, RootSecret};
use zeroize::Zeroize as _;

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

/// A session from the root secret the app kept in the Keychain, checked
/// against the account's current key record.
#[uniffi::export]
pub fn session_from_keychain(
    keys_json: String,
    root_secret: Vec<u8>,
) -> Result<Arc<Session>, KeysError> {
    let keys = AccountKeys::from_json(&keys_json)?;
    let root = take_32(root_secret)
        .and_then(|mut b| RootSecret::from_bytes(&mut b))
        .ok_or_else(|| KeysError::malformed("root secret"))?;
    keys.verify(&root)?;
    Ok(Arc::new(Session {
        account: keys.account_id,
        epoch: keys.epoch,
        root,
    }))
}

#[uniffi::export]
impl Session {
    pub fn account_id(&self) -> Vec<u8> {
        self.account.as_bytes().to_vec()
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    /// The raw root secret, only for storing in the Keychain.
    pub fn root_secret_for_keychain(&self) -> Vec<u8> {
        self.root.export().to_vec()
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
        assert_eq!(
            unlocked.root_secret_for_keychain(),
            new.session.root_secret_for_keychain()
        );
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
    fn the_keychain_copy_restores_the_session() {
        let new = create_account(b"cred".to_vec(), prf_bytes(1), "iPhone".into()).unwrap();
        let root = new.session.root_secret_for_keychain();
        let restored = session_from_keychain(new.keys_json.clone(), root).unwrap();
        assert_eq!(restored.account_id(), new.session.account_id());
        let other = create_account(b"cred".to_vec(), prf_bytes(1), "iPhone".into()).unwrap();
        let mismatch =
            session_from_keychain(new.keys_json, other.session.root_secret_for_keychain());
        assert_eq!(code(mismatch.err().unwrap()), "wrong_root_secret");
    }

    #[test]
    fn refuses_wrong_lengths_and_weak_secrets() {
        let short = create_account(b"cred".to_vec(), vec![1; 31], "x".into());
        assert_eq!(code(short.err().unwrap()), "malformed");
        let new = create_account(b"cred".to_vec(), prf_bytes(1), "x".into()).unwrap();
        let zeros = session_from_keychain(new.keys_json, vec![0; 32]);
        assert_eq!(code(zeros.err().unwrap()), "malformed");
    }

    #[test]
    fn the_prf_input_is_the_core_constant() {
        assert_eq!(prf_input(), b"srssly/v1/passkey-prf");
    }
}
