//! The bytes a relay request signature covers, as `docs/sync-protocol.md`
//! specifies, so clients and the relay can't build them differently.

use sha2::{Digest as _, Sha256};

use crate::keys::{AuthKey, AuthPublicKey};
use crate::transcript::Transcript;
use crate::{AccountId, random_bytes};

/// One request to the relay, as signed: everything that decides what it does.
#[derive(Clone, Copy, Debug)]
pub struct RelayRequest<'a> {
    /// Upper case, e.g. `POST`.
    pub method: &'a str,
    /// The relay's origin, e.g. `https://srssly.purplehatstands.com`. The
    /// relay takes its own from configuration, never from `Host`.
    pub origin: &'a str,
    /// Exactly as sent, e.g. `/v1/changes?cursor=AQ&limit=500`.
    pub path_and_query: &'a str,
    pub account: &'a AccountId,
    /// Unix time in seconds.
    pub time: u64,
    /// New for every request, retries included: Ed25519 is deterministic,
    /// so without it two identical requests would share a signature.
    pub nonce: [u8; 16],
    pub body: &'a [u8],
}

impl RelayRequest<'_> {
    /// A fresh random nonce.
    pub fn new_nonce() -> [u8; 16] {
        random_bytes()
    }

    /// The `"srssly/v4/request"` transcript of every field, with the body as
    /// its SHA-256.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut t = Transcript::new(b"srssly/v4/request");
        t.field(self.method.as_bytes())
            .field(self.origin.as_bytes())
            .field(self.path_and_query.as_bytes())
            .field(self.account.as_bytes())
            .field(&self.time.to_be_bytes())
            .field(&self.nonce)
            .field(&Sha256::digest(self.body));
        t.bytes().to_vec()
    }
}

impl AuthKey {
    /// The `Srssly-Signature` for `request`.
    pub fn sign_request(&self, request: &RelayRequest) -> [u8; 64] {
        self.sign_relay_request(&request.to_bytes())
    }
}

impl AuthPublicKey {
    /// Whether `signature` is this key's [`AuthKey::sign_request`] of `request`.
    pub fn verify_request(&self, request: &RelayRequest, signature: &[u8; 64]) -> bool {
        self.verify_relay_request(&request.to_bytes(), signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::tests::{account, assert_hex, test_root};

    fn request<'a>(account: &'a AccountId, body: &'a [u8]) -> RelayRequest<'a> {
        RelayRequest {
            method: "POST",
            origin: "https://srssly.purplehatstands.com",
            path_and_query: "/v1/records",
            account,
            time: 1_800_000_000,
            nonce: [5; 16],
            body,
        }
    }

    #[test]
    fn signature_covers_every_field() {
        let keys = test_root(0).derive(&account());
        let public = keys.auth_public_key();
        let acct = account();
        let req = request(&acct, b"{}");
        let sig = keys.auth_key.sign_request(&req);
        assert!(public.verify_request(&req, &sig));

        let other = AccountId::from_bytes([8; 16]);
        let changed = [
            RelayRequest {
                method: "PUT",
                ..req
            },
            RelayRequest {
                origin: "https://evil.example",
                ..req
            },
            RelayRequest {
                path_and_query: "/v1/records?x",
                ..req
            },
            RelayRequest {
                account: &other,
                ..req
            },
            RelayRequest {
                time: req.time + 1,
                ..req
            },
            RelayRequest {
                nonce: [6; 16],
                ..req
            },
            RelayRequest {
                body: b"{ }",
                ..req
            },
        ];
        for c in &changed {
            assert!(!public.verify_request(c, &sig), "{c:?}");
        }
    }

    #[test]
    fn nonces_differ() {
        assert_ne!(RelayRequest::new_nonce(), RelayRequest::new_nonce());
    }

    /// Expected value from `scripts/known_answers.py`.
    #[test]
    fn known_answer() {
        let keys = test_root(0).derive(&account());
        let acct = account();
        let sig = keys.auth_key.sign_request(&request(&acct, b"{}"));
        assert_hex(
            "request_signature",
            &sig,
            "6835867ed8181b2b24125afb31a55ac980b07a30eccae821eee8ea249e2f36d2486215d10e41fb7bf1997ebd5ffc56102bd6fe633fff3f7a81b60da1c37f9804",
        );
    }
}
