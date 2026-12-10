//! An unlocked account, from a passkey or from the root the browser sealed
//! with its own non-extractable key, and the signed relay requests it makes
//! (`docs/sync-protocol.md`, "Signed requests").

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use srssly_keys::{AccountId, AccountKeys, PRF_INPUT, PrfOutput, RelayRequest, RootSecret};
use wasm_bindgen::prelude::*;
use zeroize::{Zeroize as _, Zeroizing};

use crate::KeysError;

#[wasm_bindgen]
pub struct Session {
    pub(crate) account: AccountId,
    pub(crate) epoch: u32,
    pub(crate) root: RootSecret,
}

/// The input to pass to the passkey's PRF extension on every unlock.
#[wasm_bindgen(js_name = prfInput)]
pub fn prf_input() -> Vec<u8> {
    PRF_INPUT.to_vec()
}

/// Wipes `bytes` and returns them as a fixed array, or `None` at the wrong length.
fn take_32(mut bytes: Vec<u8>) -> Option<[u8; 32]> {
    let array = <[u8; 32]>::try_from(bytes.as_slice()).ok();
    bytes.zeroize();
    array
}

/// Unlocks the account in `keys_json` (fetched from the relay) with a passkey.
#[wasm_bindgen(js_name = unlockWithPasskey)]
pub fn unlock_with_passkey(
    keys_json: &str,
    credential_id: &[u8],
    prf_output: Vec<u8>,
) -> Result<Session, KeysError> {
    let prf = take_32(prf_output)
        .and_then(|mut b| PrfOutput::from_bytes(&mut b))
        .ok_or_else(|| KeysError::malformed("PRF output"))?;
    let keys = AccountKeys::from_json(keys_json)?;
    let root = keys.unlock_with_prf(credential_id, &prf)?;
    session(keys, root)
}

/// A session from the root sealed by [`Session::seal_for_device`], checked
/// against the account's current key record. `device_secret` is the ECDH
/// secret between the browser's stored key and the ephemeral key `context`.
#[wasm_bindgen(js_name = sessionFromDeviceSeal)]
pub fn session_from_device_seal(
    keys_json: &str,
    sealed_root: &[u8],
    device_secret: Vec<u8>,
    context: &[u8],
) -> Result<Session, KeysError> {
    let secret = Zeroizing::new(
        take_32(device_secret).ok_or_else(|| KeysError::malformed("device secret"))?,
    );
    let keys = AccountKeys::from_json(keys_json)?;
    let root = RootSecret::open_device_seal(&keys.account_id, &secret, context, sealed_root)?;
    session(keys, root)
}

fn session(keys: AccountKeys, root: RootSecret) -> Result<Session, KeysError> {
    keys.verify(&root)?;
    Ok(Session {
        account: keys.account_id,
        epoch: keys.epoch,
        root,
    })
}

/// The four headers that sign one request, as their header values.
#[wasm_bindgen(getter_with_clone)]
pub struct SignedHeaders {
    pub account: String,
    pub time: String,
    pub nonce: String,
    pub signature: String,
}

#[wasm_bindgen]
impl Session {
    #[wasm_bindgen(getter, js_name = accountId)]
    pub fn account_id(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.account.as_bytes())
    }

    #[wasm_bindgen(getter)]
    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    /// The root sealed for this browser, to keep in IndexedDB.
    #[wasm_bindgen(js_name = sealForDevice)]
    pub fn seal_for_device(
        &self,
        device_secret: Vec<u8>,
        context: &[u8],
    ) -> Result<Vec<u8>, KeysError> {
        let secret = Zeroizing::new(
            take_32(device_secret).ok_or_else(|| KeysError::malformed("device secret"))?,
        );
        Ok(self.root.seal_for_device(&self.account, &secret, context)?)
    }

    /// Signs one request. `time` is Unix seconds by the relay's clock;
    /// `path_and_query` and `body` must be exactly what is sent. Sign again
    /// for every retry: the nonce changes each time.
    #[wasm_bindgen(js_name = signRequest)]
    pub fn sign_request(
        &self,
        method: &str,
        origin: &str,
        path_and_query: &str,
        body: &[u8],
        time: u64,
    ) -> SignedHeaders {
        let nonce = RelayRequest::new_nonce();
        let request = RelayRequest {
            method,
            origin,
            path_and_query,
            account: &self.account,
            time,
            nonce,
            body,
        };
        let signature = self
            .root
            .derive(&self.account)
            .auth_key
            .sign_request(&request);
        SignedHeaders {
            account: self.account_id(),
            time: time.to_string(),
            nonce: URL_SAFE_NO_PAD.encode(nonce),
            signature: URL_SAFE_NO_PAD.encode(signature),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const ORIGIN: &str = "https://srssly.purplehatstands.com";

    pub(crate) fn prf_bytes(first: u8) -> Vec<u8> {
        (0..32).map(|i| first.wrapping_add(i)).collect()
    }

    /// An account made the way the iPhone makes one, as its key record's JSON.
    pub(crate) fn account() -> (AccountKeys, String) {
        let mut prf: [u8; 32] = prf_bytes(1).try_into().unwrap();
        let prf = PrfOutput::from_bytes(&mut prf).unwrap();
        let (keys, _root) = AccountKeys::create_with_prf(b"cred", &prf, "iPhone").unwrap();
        let json = keys.to_json();
        (keys, json)
    }

    fn bytes<const N: usize>(s: &str) -> [u8; N] {
        URL_SAFE_NO_PAD.decode(s).unwrap().try_into().unwrap()
    }

    #[test]
    fn unlocks_with_the_right_passkey_only() {
        let (keys, json) = account();
        let session = unlock_with_passkey(&json, b"cred", prf_bytes(1)).unwrap();
        assert_eq!(
            bytes::<16>(&session.account_id()),
            *keys.account_id.as_bytes()
        );
        assert!(unlock_with_passkey(&json, b"cred", prf_bytes(2)).is_err());
        let unknown = unlock_with_passkey(&json, b"other", prf_bytes(1));
        assert_eq!(unknown.err().unwrap().code, "unknown_passkey");
        let short = unlock_with_passkey(&json, b"cred", vec![1; 31]);
        assert_eq!(short.err().unwrap().code, "malformed");
    }

    #[test]
    fn the_sealed_root_restores_the_session() {
        let (_, json) = account();
        let session = unlock_with_passkey(&json, b"cred", prf_bytes(1)).unwrap();
        let sealed = session.seal_for_device(prf_bytes(5), b"e").unwrap();
        let restored = session_from_device_seal(&json, &sealed, prf_bytes(5), b"e").unwrap();
        assert_eq!(restored.account_id(), session.account_id());
        let wrong = session_from_device_seal(&json, &sealed, prf_bytes(6), b"e");
        assert_eq!(wrong.err().unwrap().code, "decryption_failed");
    }

    #[test]
    fn the_relay_accepts_the_signature() {
        let (keys, json) = account();
        let session = unlock_with_passkey(&json, b"cred", prf_bytes(1)).unwrap();
        let headers = session.sign_request("POST", ORIGIN, "/v1/records", b"{}", 1_800_000_000);
        assert_eq!(headers.time, "1800000000");
        // What the relay rebuilds from the headers and checks.
        let request = RelayRequest {
            method: "POST",
            origin: ORIGIN,
            path_and_query: "/v1/records",
            account: &AccountId::from_bytes(bytes(&headers.account)),
            time: 1_800_000_000,
            nonce: bytes(&headers.nonce),
            body: b"{}",
        };
        let signature = bytes(&headers.signature);
        assert!(keys.auth_public_key.verify_request(&request, &signature));
        let tampered = RelayRequest {
            body: b"{ }",
            ..request
        };
        assert!(!keys.auth_public_key.verify_request(&tampered, &signature));
        let again = session.sign_request("POST", ORIGIN, "/v1/records", b"{}", 1_800_000_000);
        assert_ne!(again.nonce, headers.nonce);
    }
}
