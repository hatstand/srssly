//! Signed relay requests (`docs/sync-protocol.md`, "Signed requests").

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use srssly_keys::RelayRequest;

use crate::Session;

/// The four headers that sign one request, as their header values.
#[derive(Debug, PartialEq, Eq, uniffi::Record)]
pub struct SignedHeaders {
    /// `Srssly-Account`
    pub account: String,
    /// `Srssly-Time`
    pub time: String,
    /// `Srssly-Nonce`, new on every call
    pub nonce: String,
    /// `Srssly-Signature`
    pub signature: String,
}

#[uniffi::export]
impl Session {
    /// Signs one request with the current epoch's auth key. `time` is Unix
    /// seconds by the relay's clock (corrected after a `clock_skew` error);
    /// `path_and_query` and `body` must be exactly what is sent. Sign again
    /// for every retry: the nonce changes each time.
    pub fn sign_request(
        &self,
        method: String,
        origin: String,
        path_and_query: String,
        body: Vec<u8>,
        time: u64,
    ) -> SignedHeaders {
        let nonce = RelayRequest::new_nonce();
        let request = RelayRequest {
            method: &method,
            origin: &origin,
            path_and_query: &path_and_query,
            account: &self.account,
            time,
            nonce,
            body: &body,
        };
        let signature = self
            .root
            .derive(&self.account)
            .auth_key
            .sign_request(&request);
        SignedHeaders {
            account: URL_SAFE_NO_PAD.encode(self.account.as_bytes()),
            time: time.to_string(),
            nonce: URL_SAFE_NO_PAD.encode(nonce),
            signature: URL_SAFE_NO_PAD.encode(signature),
        }
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use srssly_keys::{AccountId, AccountKeys, RelayRequest};

    use crate::create_account;

    fn bytes<const N: usize>(s: &str) -> [u8; N] {
        URL_SAFE_NO_PAD.decode(s).unwrap().try_into().unwrap()
    }

    #[test]
    fn the_relay_accepts_the_signature() {
        let prf = (1..=32).collect();
        let new = create_account(b"cred".to_vec(), prf, "iPhone".into()).unwrap();
        let keys = AccountKeys::from_json(&new.keys_json).unwrap();
        let origin = "https://srssly.purplehatstands.com";
        let headers = new.session.sign_request(
            "POST".into(),
            origin.into(),
            "/v1/records".into(),
            b"{}".to_vec(),
            1_800_000_000,
        );
        assert_eq!(headers.time, "1800000000");
        let account = AccountId::from_bytes(bytes(&headers.account));
        assert_eq!(account, keys.account_id);
        // What the relay rebuilds from the headers and checks.
        let request = RelayRequest {
            method: "POST",
            origin,
            path_and_query: "/v1/records",
            account: &account,
            time: 1_800_000_000,
            nonce: bytes(&headers.nonce),
            body: b"{}",
        };
        assert!(
            keys.auth_public_key
                .verify_request(&request, &bytes(&headers.signature))
        );
        let tampered = RelayRequest {
            body: b"{ }",
            ..request
        };
        assert!(
            !keys
                .auth_public_key
                .verify_request(&tampered, &bytes(&headers.signature))
        );
    }

    #[test]
    fn every_call_has_a_new_nonce() {
        let new = create_account(b"cred".to_vec(), (1..=32).collect(), "x".into()).unwrap();
        let sign = || {
            new.session
                .sign_request("GET".into(), "o".into(), "/".into(), vec![], 1)
        };
        assert_ne!(sign().nonce, sign().nonce);
    }
}
