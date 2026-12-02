//! The feed proxy: browsers can't read most feeds directly, because feed
//! sites don't send CORS headers, so the web client fetches them here.
//! It keeps nothing: no cache, no log of what was fetched.

pub mod guard;

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use reqwest::Url;

use crate::{ApiError, Authed, Relay};

/// The biggest body passed on, after decompression.
pub const MAX_BODY: usize = 10 << 20;
pub const MAX_REDIRECTS: usize = 5;

/// The HTTP client the proxy fetches with.
pub struct Fetcher {
    pub client: reqwest::Client,
    /// Off only in tests, which fetch from a server on loopback.
    public_only: bool,
}

impl Fetcher {
    pub fn new(public_only: bool) -> Self {
        // reqwest is built without a bundled crypto provider; use ring's.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut builder = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent("Srssly/1 (feed reader; +https://github.com/hatstand/srssly)");
        if public_only {
            builder = builder.dns_resolver(Arc::new(guard::PublicResolver));
        }
        let client = builder.build().expect("valid HTTP client settings");
        Self {
            client,
            public_only,
        }
    }

    pub fn allowed(&self, raw: &str) -> Option<Url> {
        if self.public_only {
            guard::check_url(raw)
        } else {
            Url::parse(raw).ok()
        }
    }
}

/// `GET /v1/fetch?url=<url>`: fetches one public URL for a signed-in
/// account, following up to five redirects, and passes on the upstream
/// status, body and validators. `If-None-Match` and `If-Modified-Since`
/// go upstream as sent.
///
/// The signature only admits the request: the account is dropped before
/// the fetch, and the proxy sees the URL and validators alone, so no code
/// past this point can tie what was fetched to who asked.
pub async fn fetch(
    state: State<Arc<Relay>>,
    headers: HeaderMap,
    query: axum::extract::RawQuery,
    authed: Authed,
) -> Result<Response, ApiError> {
    drop(authed);
    let validators = [header::IF_NONE_MATCH, header::IF_MODIFIED_SINCE]
        .into_iter()
        .filter_map(|name| Some((name.clone(), headers.get(&name)?.clone())))
        .collect();
    proxy(state, validators, query).await
}

/// The proxy itself, with no account check, so a router that
/// authenticates some other way can mount it too.
pub async fn proxy(
    State(relay): State<Arc<Relay>>,
    headers: HeaderMap,
    query: axum::extract::RawQuery,
) -> Result<Response, ApiError> {
    let target = url::form_urlencoded::parse(query.0.unwrap_or_default().as_bytes())
        .find(|(k, _)| k == "url")
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default();
    let fetcher = &relay.fetcher;
    let mut url = fetcher
        .allowed(&target)
        .ok_or_else(|| ApiError::malformed("url must be public http(s)"))?;
    let (mut permanent, mut all_permanent) = (None, true);
    let mut upstream = None;
    for _ in 0..=MAX_REDIRECTS {
        let mut request = fetcher.client.get(url.clone());
        for name in [header::IF_NONE_MATCH, header::IF_MODIFIED_SINCE] {
            if let Some(v) = headers.get(&name) {
                request = request.header(name, v);
            }
        }
        let response = request
            .send()
            .await
            .map_err(|e| bad_gateway(e.without_url()))?;
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|l| l.to_str().ok());
        let next = match location {
            Some(l) if response.status().is_redirection() => url.join(l).ok(),
            _ => None,
        };
        let Some(next) = next else {
            upstream = Some(response);
            break;
        };
        url = fetcher
            .allowed(next.as_str())
            .ok_or_else(|| ApiError::malformed("redirect to a non-public URL"))?;
        all_permanent &= matches!(response.status().as_u16(), 301 | 308);
        if all_permanent {
            permanent = Some(url.clone());
        }
    }
    let mut upstream = upstream.ok_or_else(|| bad_gateway("too many redirects"))?;
    let content_type = upstream.headers().get(header::CONTENT_TYPE).cloned();
    let mut body = Vec::new();
    while let Some(chunk) = upstream
        .chunk()
        .await
        .map_err(|e| bad_gateway(e.without_url()))?
    {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BODY {
            return Err(bad_gateway("response too large"));
        }
    }
    let not_modified = upstream.status() == StatusCode::NOT_MODIFIED;
    if !not_modified && !allowed_type(content_type.as_ref(), &body) {
        return Err(bad_gateway("not a feed or page"));
    }

    let mut response = Response::new(Body::from(body));
    *response.status_mut() = upstream.status();
    let h = response.headers_mut();
    for name in [header::ETAG, header::LAST_MODIFIED] {
        if let Some(v) = upstream.headers().get(&name) {
            h.insert(name, v.clone());
        }
    }
    let typed = content_type.unwrap_or(HeaderValue::from_static("application/octet-stream"));
    h.insert(header::CONTENT_TYPE, typed);
    h.insert("srssly-upstream-status", upstream.status().as_u16().into());
    h.insert("srssly-final-url", header_value(url.as_str()));
    if let Some(p) = permanent {
        h.insert("srssly-permanent-url", header_value(p.as_str()));
    }
    // The body is someone else's page on our origin: never let it run.
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox; default-src 'none'"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// Feeds and pages: `text/*` and XML/JSON types. Untyped bodies only if they
/// look like markup or JSON.
pub fn allowed_type(content_type: Option<&HeaderValue>, body: &[u8]) -> bool {
    let ct = content_type
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let essence = ct.split(';').next().unwrap_or("").trim();
    if essence.is_empty() || essence == "application/octet-stream" {
        let start = body
            .iter()
            .find(|b| !b.is_ascii_whitespace() && **b != 0xef && **b != 0xbb && **b != 0xbf);
        return matches!(start, Some(b'<' | b'{'));
    }
    essence.starts_with("text/")
        || essence.starts_with("application/")
            && ["xml", "json", "rss", "atom", "rdf"]
                .iter()
                .any(|t| essence.contains(t))
}

pub fn header_value(s: &str) -> HeaderValue {
    HeaderValue::from_str(s).unwrap_or(HeaderValue::from_static(""))
}

pub fn bad_gateway(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(StatusCode::BAD_GATEWAY, "upstream", e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_types() {
        let ok = |ct: &str, body: &str| {
            allowed_type(Some(&HeaderValue::from_str(ct).unwrap()), body.as_bytes())
        };
        for ct in [
            "application/rss+xml",
            "application/x-rss+xml",
            "application/feed+json",
            "text/html; charset=utf-8",
            "TEXT/XML",
        ] {
            assert!(ok(ct, ""), "{ct}");
        }
        assert!(!ok("application/zip", "<rss/>"));
        assert!(!ok("image/png", "<rss/>"));
        assert!(ok("application/octet-stream", "\n <rss/>"));
        assert!(!ok("application/octet-stream", "PK\x03"));
        assert!(allowed_type(None, b"\xef\xbb\xbf<?xml?>"));
        assert!(!allowed_type(None, b""));
    }

    mod route {

        use axum::Router;
        use axum::http::StatusCode;
        use axum::response::IntoResponse;
        use axum::routing::get;
        use http_body_util::BodyExt as _;
        use tower::ServiceExt as _;

        use crate::Registration;
        use crate::testing::TestRelay;

        /// Serves `app` on loopback and returns its base URL.
        async fn upstream(app: Router) -> String {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            format!("http://{addr}")
        }

        fn feeds() -> Router {
            let rss = |h: axum::http::HeaderMap| async move {
                if h.get("if-none-match").is_some_and(|v| v == "\"1\"") {
                    return StatusCode::NOT_MODIFIED.into_response();
                }
                (
                    [("content-type", "application/rss+xml"), ("etag", "\"1\"")],
                    "<rss/>",
                )
                    .into_response()
            };
            Router::new()
                .route("/rss", get(rss))
                .route(
                    "/old",
                    get(|| async { (StatusCode::MOVED_PERMANENTLY, [("location", "/moved")]) }),
                )
                .route(
                    "/moved",
                    get(|| async { (StatusCode::FOUND, [("location", "/rss")]) }),
                )
                .route(
                    "/loop",
                    get(|| async { (StatusCode::FOUND, [("location", "/loop")]) }),
                )
                .route(
                    "/smbc",
                    get(|| async {
                        (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            [("content-type", "text/html")],
                            "<html>",
                        )
                    }),
                )
                .route(
                    "/zip",
                    get(|| async { ([("content-type", "application/zip")], "PK") }),
                )
                .route(
                    "/raw",
                    get(|| async { ([("content-type", "application/octet-stream")], "\n<rss/>") }),
                )
                .route("/huge", get(|| async { "x".repeat(super::MAX_BODY + 1) }))
        }

        async fn get_via(
            t: &TestRelay,
            url: &str,
            etag: Option<&str>,
        ) -> (StatusCode, axum::http::HeaderMap, String) {
            let (keys, root) = t.account().await;
            let path = format!(
                "/v1/fetch?url={}",
                url::form_urlencoded::byte_serialize(url.as_bytes()).collect::<String>()
            );
            let mut request = t.signed("GET", &path, &keys.account_id, &root, "");
            if let Some(e) = etag {
                request
                    .headers_mut()
                    .insert("if-none-match", e.parse().unwrap());
            }
            let response = t.app.clone().oneshot(request).await.unwrap();
            let (status, headers) = (response.status(), response.headers().clone());
            let body = response.into_body().collect().await.unwrap().to_bytes();
            (status, headers, String::from_utf8_lossy(&body).into_owned())
        }

        #[tokio::test]
        async fn passes_feeds_validators_and_redirects_through() {
            let t = TestRelay::local_fetch();
            let base = upstream(feeds()).await;
            let (status, h, body) = get_via(&t, &format!("{base}/rss"), None).await;
            assert_eq!((status, body.as_str()), (StatusCode::OK, "<rss/>"));
            assert_eq!(h["etag"], "\"1\"");
            assert_eq!(h["content-security-policy"], "sandbox; default-src 'none'");
            assert_eq!(
                get_via(&t, &format!("{base}/rss"), Some("\"1\"")).await.0,
                StatusCode::NOT_MODIFIED
            );

            let (status, h, _) = get_via(&t, &format!("{base}/old"), None).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(h["srssly-final-url"], format!("{base}/rss").as_str());
            assert_eq!(h["srssly-permanent-url"], format!("{base}/moved").as_str());
            assert_eq!(
                get_via(&t, &format!("{base}/loop"), None).await.0,
                StatusCode::BAD_GATEWAY
            );
        }

        #[tokio::test]
        async fn passes_error_pages_but_not_binaries_or_huge_bodies() {
            let t = TestRelay::local_fetch();
            let base = upstream(feeds()).await;
            let (status, h, _) = get_via(&t, &format!("{base}/smbc"), None).await;
            assert_eq!(
                (status, &h["srssly-upstream-status"]),
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &"500".parse::<axum::http::HeaderValue>().unwrap()
                )
            );
            assert_eq!(
                get_via(&t, &format!("{base}/raw"), None).await.0,
                StatusCode::OK
            );
            assert_eq!(
                get_via(&t, &format!("{base}/zip"), None).await.0,
                StatusCode::BAD_GATEWAY
            );
            assert_eq!(
                get_via(&t, &format!("{base}/huge"), None).await.0,
                StatusCode::BAD_GATEWAY
            );
        }

        #[tokio::test]
        async fn refuses_private_targets() {
            let t = TestRelay::new(Registration::Open);
            let base = upstream(feeds()).await;
            let (status, _, _) = get_via(&t, &format!("{base}/rss"), None).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
        }
    }
}
