//! Helpers for handler tests.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::Request;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::StatusCode;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use http_body_util::BodyExt as _;
use srssly_keys::{AccountId, AccountKeys, RelayRequest, RootSecret, SoftPasskey};
use tower::ServiceExt as _;

use crate::{Config, Registration, Relay, Store, router};

pub const NOW: u64 = 1_800_000_000;
pub const ORIGIN: &str = "https://relay.test";

/// A relay with an in-memory store and a clock stopped at [`NOW`].
pub struct TestRelay {
    pub relay: Arc<Relay>,
    pub app: Router,
}

impl TestRelay {
    pub fn new(registration: Registration) -> Self {
        Self::configured(|c| c.registration = registration)
    }

    /// A relay whose test config `f` adjusts.
    pub fn configured(f: impl FnOnce(&mut Config)) -> Self {
        Self::build(f, true)
    }

    /// A relay whose feed proxy may fetch from loopback, for tests that run
    /// their own upstream server.
    pub fn local_fetch() -> Self {
        Self::build(|_| {}, false)
    }

    fn build(f: impl FnOnce(&mut Config), public_only: bool) -> Self {
        let mut config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            origin: ORIGIN.into(),
            database: ":memory:".into(),
            registration: Registration::Open,
            quota: Default::default(),
            trusted_proxies: Vec::new(),
            web_dir: None,
        };
        f(&mut config);
        let mut relay =
            Arc::into_inner(Relay::new(config, Store::open_in_memory().unwrap())).unwrap();
        relay.now = || NOW;
        relay.fetcher = crate::fetch::Fetcher::new(public_only);
        let relay = Arc::new(relay);
        let peer = std::net::SocketAddr::from(([192, 0, 2, 1], 1234));
        let app = router(relay.clone()).layer(MockConnectInfo(peer));
        Self { relay, app }
    }

    /// A new account, created on this relay.
    pub async fn account(&self) -> (AccountKeys, RootSecret) {
        let (keys, root) = AccountKeys::create(&SoftPasskey::generate(), "phone").unwrap();
        let body = format!(r#"{{"keys": {}}}"#, keys.to_json());
        let request = self.signed("POST", "/v1/accounts", &keys.account_id, &root, &body);
        assert_eq!(send(&self.app, request).await.0, StatusCode::CREATED);
        (keys, root)
    }

    /// A request signed by `root`'s auth key for `account`, with a fresh nonce.
    pub fn signed(
        &self,
        method: &str,
        path: &str,
        account: &AccountId,
        root: &RootSecret,
        body: &str,
    ) -> Request {
        let nonce = RelayRequest::new_nonce();
        let signature = root.derive(account).auth_key.sign_request(&RelayRequest {
            method,
            origin: ORIGIN,
            path_and_query: path,
            account,
            time: NOW,
            nonce,
            body: body.as_bytes(),
        });
        Request::builder()
            .method(method)
            .uri(path)
            .header("srssly-account", B64.encode(account.as_bytes()))
            .header("srssly-time", NOW.to_string())
            .header("srssly-nonce", B64.encode(nonce))
            .header("srssly-signature", B64.encode(signature))
            .body(Body::from(body.to_owned()))
            .unwrap()
    }
}

/// Sends `request`, returning the status and the body as JSON (null if it
/// isn't JSON).
pub async fn send(app: &Router, request: Request) -> (StatusCode, serde_json::Value) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or_default())
}
