//! Request signatures, as "Signed requests" in `docs/sync-protocol.md`
//! specifies.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use axum::http::{HeaderMap, StatusCode};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use srssly_keys::{AccountId, AuthPublicKey, KnownEpoch, RelayRequest};

use crate::limits::Bucket;
use crate::{ApiError, Relay};

/// How far `Srssly-Time` may be from the relay's clock.
pub const MAX_SKEW: Duration = Duration::from_secs(60);
/// How long a nonce is remembered: longer than the whole window.
const NONCE_TTL: Duration = Duration::from_secs(120);

/// A request with well-formed signature headers and a time within
/// [`MAX_SKEW`], whose signature hasn't been checked yet. Its account and
/// body are only readable through the [`Authed`] that
/// [`verify`](Self::verify) returns, so a handler can't act on them unchecked.
/// Routes that check against the stored record's key take [`Authed`] directly.
pub struct Signed {
    account: AccountId,
    time: u64,
    nonce: [u8; 16],
    signature: [u8; 64],
    method: String,
    path_and_query: String,
    body: Bytes,
}

/// A request whose signature has been checked. Only [`Signed::verify`] makes
/// one. As an extractor it checks against the stored record's current auth
/// key; an unknown account is `unauthorized`, like a bad signature.
pub struct Authed {
    account: AccountId,
    body: Bytes,
}

impl Authed {
    pub fn account(&self) -> &AccountId {
        &self.account
    }

    pub fn body(&self) -> &Bytes {
        &self.body
    }
}

impl FromRequest<Arc<Relay>> for Authed {
    type Rejection = ApiError;

    async fn from_request(req: Request, relay: &Arc<Relay>) -> Result<Self, ApiError> {
        let signed = Signed::from_request(req, relay).await?;
        let known: Option<String> = relay
            .store
            .conn()
            .query_row(
                "SELECT known_epoch FROM accounts WHERE account_id = ?1",
                [signed.account.as_bytes()],
                |r| r.get(0),
            )
            .ok();
        let known: KnownEpoch = known
            .and_then(|k| serde_json::from_str(&k).ok())
            .ok_or_else(ApiError::unauthorized)?;
        signed.verify(relay, &known.auth_public_key)
    }
}

impl FromRequest<Arc<Relay>> for Signed {
    type Rejection = ApiError;

    async fn from_request(req: Request, relay: &Arc<Relay>) -> Result<Self, ApiError> {
        let h = req.headers();
        let (Some(account), Some(time), Some(nonce), Some(signature)) = (
            header_bytes(h, "srssly-account"),
            header(h, "srssly-time").and_then(|t| t.parse::<u64>().ok()),
            header_bytes(h, "srssly-nonce"),
            header_bytes(h, "srssly-signature"),
        ) else {
            return Err(ApiError::unauthorized());
        };
        let now = (relay.now)();
        if now.abs_diff(time) > MAX_SKEW.as_secs() {
            let mut e = ApiError::new(StatusCode::UNAUTHORIZED, "clock_skew", "check your clock");
            e.server_time = Some(now);
            return Err(e);
        }
        let method = req.method().as_str().to_owned();
        let uri = req.uri();
        let path_and_query = uri.path_and_query().map_or(uri.path(), |p| p.as_str());
        let path_and_query = path_and_query.to_owned();
        let body = Bytes::from_request(req, relay)
            .await
            .map_err(|e| ApiError::malformed(e.body_text()))?;
        Ok(Self {
            account: AccountId::from_bytes(account),
            time,
            nonce,
            signature,
            method,
            path_and_query,
            body,
        })
    }
}

impl Signed {
    /// The account the request claims, for finding the key to check it with.
    pub fn unverified_account(&self) -> &AccountId {
        &self.account
    }

    /// The body, for routes whose key comes from the body itself.
    pub fn unverified_body(&self) -> &Bytes {
        &self.body
    }

    /// Checks the signature with `key`, then that the nonce is new.
    pub fn verify(&self, relay: &Relay, key: &AuthPublicKey) -> Result<Authed, ApiError> {
        let request = RelayRequest {
            method: &self.method,
            origin: &relay.config.origin,
            path_and_query: &self.path_and_query,
            account: &self.account,
            time: self.time,
            nonce: self.nonce,
            body: &self.body,
        };
        if !key.verify_request(&request, &self.signature) {
            return Err(ApiError::unauthorized());
        }
        let mut nonces = relay.nonces.lock().unwrap_or_else(|e| e.into_inner());
        if !nonces.insert(*self.account.as_bytes(), self.nonce, (relay.now)()) {
            return Err(ApiError::new(
                StatusCode::UNAUTHORIZED,
                "replay",
                "nonce reused",
            ));
        }
        drop(nonces);
        relay.rate_limit(Bucket::Account(*self.account.as_bytes()))?;
        Ok(Authed {
            account: self.account,
            body: self.body.clone(),
        })
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

fn header_bytes<const N: usize>(headers: &HeaderMap, name: &str) -> Option<[u8; N]> {
    B64.decode(header(headers, name)?).ok()?.try_into().ok()
}

/// The `(account, nonce)` pairs seen in the last [`NONCE_TTL`]. In
/// memory only: a restart forgets them, which the protocol allows for.
#[derive(Default)]
pub struct NonceCache {
    seen: HashSet<AccountNonce>,
    by_age: VecDeque<(u64, AccountNonce)>,
}

type AccountNonce = ([u8; 16], [u8; 16]);

impl NonceCache {
    /// Records the pair, or returns false if it was already seen.
    fn insert(&mut self, account: [u8; 16], nonce: [u8; 16], now: u64) -> bool {
        while let Some(&(at, key)) = self.by_age.front() {
            if now.saturating_sub(at) < NONCE_TTL.as_secs() {
                break;
            }
            self.seen.remove(&key);
            self.by_age.pop_front();
        }
        let fresh = self.seen.insert((account, nonce));
        if fresh {
            self.by_age.push_back((now, (account, nonce)));
        }
        fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::Body;
    use axum::routing::post;
    use http_body_util::BodyExt as _;
    use srssly_keys::{AccountKeys, AuthKey, SoftPasskey};
    use tower::ServiceExt as _;

    const NOW: u64 = 1_800_000_000;

    async fn echo(authed: Authed) -> Bytes {
        authed.body
    }

    /// A relay at [`NOW`] holding one account, and that account's auth key.
    fn setup() -> (Router, AccountId, AuthKey) {
        let (keys, root) = AccountKeys::create(&SoftPasskey::generate(), "a").unwrap();
        let known = keys.verify(&root).unwrap();
        let mut relay = Arc::into_inner(crate::tests::test_relay()).unwrap();
        relay.now = || NOW;
        relay
            .store
            .conn()
            .execute(
                "INSERT INTO accounts (account_id, keys, revision, known_epoch, created)
                 VALUES (?1, ?2, 1, ?3, 0)",
                (
                    keys.account_id.as_bytes(),
                    keys.to_json(),
                    serde_json::to_string(&known).unwrap(),
                ),
            )
            .unwrap();
        let app = Router::new()
            .route("/v1/echo", post(echo))
            .with_state(Arc::new(relay));
        let auth_key = root.derive(&keys.account_id).auth_key;
        (app, keys.account_id, auth_key)
    }

    struct Req {
        path: &'static str,
        time: u64,
        nonce: [u8; 16],
        body: &'static [u8],
    }

    const REQ: Req = Req {
        path: "/v1/echo?x=1",
        time: NOW,
        nonce: [9; 16],
        body: b"hello",
    };

    fn signed(account: &AccountId, key: &AuthKey, r: &Req) -> Request {
        let signature = key.sign_request(&RelayRequest {
            method: "POST",
            origin: "https://relay.test",
            path_and_query: r.path,
            account,
            time: r.time,
            nonce: r.nonce,
            body: r.body,
        });
        Request::post(r.path)
            .header("srssly-account", B64.encode(account.as_bytes()))
            .header("srssly-time", r.time.to_string())
            .header("srssly-nonce", B64.encode(r.nonce))
            .header("srssly-signature", B64.encode(signature))
            .body(Body::from(r.body))
            .unwrap()
    }

    async fn send(app: &Router, request: Request) -> (StatusCode, serde_json::Value, Bytes) {
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&body).unwrap_or_default();
        (status, json, body)
    }

    #[tokio::test]
    async fn accepts_a_signed_request_once() {
        let (app, account, key) = setup();
        let (status, _, body) = send(&app, signed(&account, &key, &REQ)).await;
        assert_eq!((status, &body[..]), (StatusCode::OK, &b"hello"[..]));
        let (status, json, _) = send(&app, signed(&account, &key, &REQ)).await;
        assert_eq!(
            (status, json["error"].as_str()),
            (StatusCode::UNAUTHORIZED, Some("replay"))
        );
        let again = Req {
            nonce: [8; 16],
            ..REQ
        };
        assert_eq!(
            send(&app, signed(&account, &key, &again)).await.0,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn refuses_a_time_outside_the_window() {
        let (app, account, key) = setup();
        let late = Req {
            time: NOW - MAX_SKEW.as_secs() - 1,
            ..REQ
        };
        let (status, json, _) = send(&app, signed(&account, &key, &late)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(json["error"], "clock_skew");
        assert_eq!(json["server_time"], NOW);
        let edge = Req {
            time: NOW + MAX_SKEW.as_secs(),
            ..REQ
        };
        assert_eq!(
            send(&app, signed(&account, &key, &edge)).await.0,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn every_failure_is_unauthorized() {
        let (app, account, key) = setup();
        let unauthorized = |(status, json, _): (StatusCode, serde_json::Value, Bytes)| {
            status == StatusCode::UNAUTHORIZED && json["error"] == "unauthorized"
        };
        // Signed for another path, body, or by another key or account.
        let mut moved = signed(&account, &key, &REQ);
        *moved.uri_mut() = "/v1/echo?x=2".parse().unwrap();
        assert!(unauthorized(send(&app, moved).await));
        let (parts, _) = signed(&account, &key, &REQ).into_parts();
        let swapped = Request::from_parts(parts, Body::from("other"));
        assert!(unauthorized(send(&app, swapped).await));
        let (_, other_account, other_key) = setup();
        assert!(unauthorized(
            send(&app, signed(&account, &other_key, &REQ)).await
        ));
        assert!(unauthorized(
            send(&app, signed(&other_account, &other_key, &REQ)).await
        ));
        let mut bare = signed(&account, &key, &REQ);
        bare.headers_mut().remove("srssly-nonce");
        assert!(unauthorized(send(&app, bare).await));
    }

    #[test]
    fn nonces_expire() {
        let mut cache = NonceCache::default();
        assert!(cache.insert([1; 16], [2; 16], 100));
        assert!(cache.insert([3; 16], [2; 16], 100));
        assert!(!cache.insert([1; 16], [2; 16], 100 + NONCE_TTL.as_secs() - 1));
        assert!(cache.insert([1; 16], [2; 16], 100 + NONCE_TTL.as_secs()));
        assert_eq!(cache.seen.len(), 1);
    }
}
