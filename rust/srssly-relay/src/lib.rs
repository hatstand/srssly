//! The Srssly sync relay: stores each account's key record and encrypted
//! sync records, and sees nothing else. The wire protocol is
//! `docs/sync-protocol.md`.

mod accounts;
mod auth;
mod b64;
mod config;
mod error;
pub mod fetch;
mod limits;
mod pairing;
mod records;
pub mod store;
#[cfg(test)]
mod testing;
mod web;

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::routing::{get, post};

pub use auth::{Authed, Signed};
pub use config::{Config, Quota, Registration};
pub use error::ApiError;
pub use store::Store;

/// What every handler shares.
pub struct Relay {
    pub config: Config,
    pub store: Store,
    nonces: Mutex<auth::NonceCache>,
    limiter: Mutex<limits::RateLimiter>,
    /// Fetches feeds for the web client.
    pub fetcher: fetch::Fetcher,
    /// Unix time in seconds; tests replace it.
    pub now: fn() -> u64,
}

impl Relay {
    pub fn new(config: Config, store: Store) -> Arc<Self> {
        Arc::new(Self {
            config,
            store,
            nonces: Mutex::default(),
            limiter: Mutex::default(),
            fetcher: fetch::Fetcher::new(true),
            now: || {
                let since_epoch =
                    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                since_epoch.expect("the clock is after 1970").as_secs()
            },
        })
    }
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).expect("system random number generator failed");
    out
}

/// Every route the relay serves.
pub fn router(relay: Arc<Relay>) -> Router {
    let api = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/v1/accounts", post(accounts::create))
        .route(
            "/v1/account/keys",
            get(accounts::get_keys).put(accounts::put_keys),
        )
        .route("/v1/account", axum::routing::delete(accounts::delete))
        .route("/v1/records", post(records::write))
        .route("/v1/changes", get(records::changes))
        .route("/v1/fetch", get(fetch::fetch))
        .route("/v1/pairing", post(pairing::open))
        .route("/v1/pairing/{mailbox}", get(pairing::get).put(pairing::put))
        .route("/v1/passkeys/{lookup}", get(accounts::lookup))
        .route("/v1/recovery/{lookup}", get(accounts::lookup))
        .with_state(relay.clone());
    // The API's own routes, unknown `/v1/` paths included, come first.
    match &relay.config.web_dir {
        Some(dir) => api.merge(web::files(dir)),
        None => api,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::extract::connect_info::MockConnectInfo;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt as _;
    use tower::ServiceExt as _;

    pub(crate) fn test_relay() -> Arc<Relay> {
        let config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            origin: "https://relay.test".into(),
            database: ":memory:".into(),
            registration: Registration::Open,
            quota: Default::default(),
            trusted_proxies: Vec::new(),
            web_dir: None,
        };
        Relay::new(config, Store::open_in_memory().unwrap())
    }

    #[tokio::test]
    async fn health_check() {
        let request = Request::get("/healthz").body(Body::empty()).unwrap();
        let response = router(test_relay()).oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"ok");
    }

    #[tokio::test]
    async fn unknown_paths_are_not_found() {
        let request = Request::get("/v1/nope").body(Body::empty()).unwrap();
        let response = router(test_relay()).oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn web_files_sit_behind_the_api() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "app").unwrap();
        std::fs::write(dir.path().join("healthz"), "file").unwrap();
        let mut config = test_relay().config.clone();
        config.web_dir = Some(dir.path().into());
        let app = router(Relay::new(config, Store::open_in_memory().unwrap()));
        for (path, status, body) in [
            ("/", StatusCode::OK, &b"app"[..]),
            ("/healthz", StatusCode::OK, b"ok"),
        ] {
            let request = Request::get(path).body(Body::empty()).unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), status);
            let got = response.into_body().collect().await.unwrap().to_bytes();
            assert_eq!(&got[..], body);
        }
        let request = Request::get("/v1/nope").body(Body::empty()).unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    /// Every route, and whether it needs a signature. New routes go here
    /// too, so one that forgets to take `Authed` or `Signed` fails.
    const ROUTES: &[(&str, &str, bool)] = &[
        ("GET", "/healthz", false),
        ("POST", "/v1/accounts", true),
        ("GET", "/v1/account/keys", true),
        ("GET", "/v1/passkeys/x", false),
        ("GET", "/v1/recovery/x", false),
        ("PUT", "/v1/account/keys", true),
        ("POST", "/v1/records", true),
        ("GET", "/v1/changes", true),
        ("GET", "/v1/fetch", true),
        ("POST", "/v1/pairing", false),
        ("GET", "/v1/pairing/x", false),
        ("PUT", "/v1/pairing/x", true),
        ("DELETE", "/v1/account", true),
    ];

    #[tokio::test]
    async fn signed_routes_refuse_unsigned_requests() {
        let peer = std::net::SocketAddr::from(([192, 0, 2, 1], 1));
        let app = router(test_relay()).layer(MockConnectInfo(peer));
        for &(method, path, signed) in ROUTES {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::from("{}"))
                .unwrap();
            let status = app.clone().oneshot(request).await.unwrap().status();
            assert_eq!(
                status == StatusCode::UNAUTHORIZED,
                signed,
                "{method} {path}: {status}"
            );
        }
    }
}
