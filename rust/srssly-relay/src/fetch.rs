//! The feed proxy: browsers can't read most feeds directly, because feed
//! sites don't send CORS headers, so the web client fetches them here.
//! It keeps nothing: no cache, no log of what was fetched.

pub mod guard;

use std::sync::Arc;
use std::time::Duration;

use axum::http::{HeaderValue, StatusCode};
use reqwest::Url;

use crate::ApiError;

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
}
