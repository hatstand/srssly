//! Rate limits and the client IP they key on, as "Limits" in
//! `docs/sync-protocol.md` specifies. Counters live in memory.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::StatusCode;
use axum::http::request::Parts;

use crate::{ApiError, Relay};

/// What a counter counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bucket {
    /// Signed requests by one account: 600 a minute.
    Account([u8; 16]),
    /// Unsigned lookups and pairing calls from one IP: 60 a minute.
    Unsigned(IpAddr),
    /// New accounts from one IP: 10 a day.
    SignUp(IpAddr),
}

impl Bucket {
    fn limit(self) -> (u32, u64) {
        match self {
            Self::Account(_) => (600, 60),
            Self::Unsigned(_) => (60, 60),
            Self::SignUp(_) => (10, 86_400),
        }
    }
}

/// Fixed-window counters: each bucket's window starts at its first request.
#[derive(Default)]
pub struct RateLimiter {
    windows: HashMap<Bucket, (u64, u32)>,
}

impl RateLimiter {
    /// Counts a request, or refuses it with `rate_limited` and `Retry-After`.
    pub fn check(&mut self, bucket: Bucket, now: u64) -> Result<(), ApiError> {
        if self.windows.len() > 100_000 {
            self.windows
                .retain(|b, (start, _)| now < *start + b.limit().1);
        }
        let (limit, window) = bucket.limit();
        let (start, count) = self.windows.entry(bucket).or_insert((now, 0));
        if now >= *start + window {
            (*start, *count) = (now, 0);
        }
        if *count >= limit {
            let mut e = ApiError::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited", "slow down");
            e.retry_after = Some(*start + window - now);
            return Err(e);
        }
        *count += 1;
        Ok(())
    }
}

impl Relay {
    pub fn rate_limit(&self, bucket: Bucket) -> Result<(), ApiError> {
        let mut limiter = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
        limiter.check(bucket, (self.now)())
    }
}

/// The client's IP: the peer's address, or the last `X-Forwarded-For`
/// entry when the peer is a trusted proxy (`SRSSLY_TRUSTED_PROXIES`).
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<Arc<Relay>> for ClientIp {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, relay: &Arc<Relay>) -> Result<Self, ApiError> {
        let ConnectInfo(peer) = ConnectInfo::<SocketAddr>::from_request_parts(parts, relay)
            .await
            .expect("served with connect info");
        let peer = peer.ip().to_canonical();
        if !relay
            .config
            .trusted_proxies
            .iter()
            .any(|n| n.contains(&peer))
        {
            return Ok(Self(peer));
        }
        let forwarded = parts.headers.get_all("x-forwarded-for").iter().next_back();
        let forwarded = forwarded.and_then(|v| v.to_str().ok());
        let client = forwarded.and_then(|v| v.rsplit(',').next()?.trim().parse().ok());
        Ok(Self(client.unwrap_or(peer)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestRelay, send};
    use axum::Router;
    use axum::body::Body;
    use axum::extract::Request;
    use axum::extract::connect_info::MockConnectInfo;
    use axum::routing::get;
    use http_body_util::BodyExt as _;
    use tower::ServiceExt as _;

    #[test]
    fn counts_per_bucket_and_window() {
        let mut limiter = RateLimiter::default();
        let account = Bucket::Account([1; 16]);
        for _ in 0..600 {
            limiter.check(account, 1000).unwrap();
        }
        let refused = limiter.check(account, 1030).unwrap_err();
        assert_eq!(
            (refused.code, refused.retry_after),
            ("rate_limited", Some(30))
        );
        limiter.check(Bucket::Account([2; 16]), 1030).unwrap();
        limiter.check(account, 1060).unwrap();
    }

    async fn client_ip(proxies: &str, peer: [u8; 4], forwarded: Option<&str>) -> String {
        let t = TestRelay::configured(|c| c.trusted_proxies = vec![proxies.parse().unwrap()]);
        let app = Router::new()
            .route(
                "/ip",
                get(|ClientIp(ip): ClientIp| async move { ip.to_string() }),
            )
            .with_state(t.relay)
            .layer(MockConnectInfo(SocketAddr::from((peer, 1))));
        let mut request = Request::get("/ip");
        if let Some(f) = forwarded {
            request = request.header("x-forwarded-for", f);
        }
        let response = app
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        String::from_utf8(body.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn trusts_forwarded_for_only_from_the_proxy() {
        let forwarded = Some("10.0.0.1, 198.51.100.7");
        assert_eq!(
            client_ip("172.18.0.0/16", [172, 18, 0, 2], forwarded).await,
            "198.51.100.7"
        );
        assert_eq!(
            client_ip("172.18.0.0/16", [172, 18, 0, 2], None).await,
            "172.18.0.2"
        );
        assert_eq!(
            client_ip("172.18.0.0/16", [203, 0, 113, 9], forwarded).await,
            "203.0.113.9"
        );
    }

    #[tokio::test]
    async fn ten_accounts_a_day_per_ip() {
        let t = TestRelay::new(crate::Registration::Open);
        for _ in 0..10 {
            t.account().await;
        }
        let (keys, root) =
            srssly_keys::AccountKeys::create(&srssly_keys::SoftPasskey::generate(), "x").unwrap();
        let body = format!(r#"{{"keys": {}}}"#, keys.to_json());
        let request = t.signed("POST", "/v1/accounts", &keys.account_id, &root, &body);
        let (status, json) = send(&t.app, request).await;
        assert_eq!(
            (status, &json["error"]),
            (
                StatusCode::TOO_MANY_REQUESTS,
                &serde_json::json!("rate_limited")
            )
        );
    }
}
