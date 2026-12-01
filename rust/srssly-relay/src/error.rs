use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// An error response: a status and `{"error": code, "message": text}`.
/// Clients act on the code only; the codes are listed at the end of
/// `docs/sync-protocol.md`.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    /// Sent with `clock_skew`, so the client can correct its clock.
    pub server_time: Option<u64>,
    /// Seconds, sent as `Retry-After` with `rate_limited`.
    pub retry_after: Option<u64>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            server_time: None,
            retry_after: None,
        }
    }

    pub fn malformed(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "malformed", message)
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code, message)
    }

    pub fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthorized", "bad signature")
    }
}

/// A database failure: logged, and a bare 500 for the client.
impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("srssly-relay: database: {e}");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "internal error",
        )
    }
}

/// A key record srssly-keys refused.
impl From<srssly_keys::Error> for ApiError {
    fn from(e: srssly_keys::Error) -> Self {
        use srssly_keys::Error as E;
        match e {
            E::UnsupportedVersion(_) => Self::new(
                StatusCode::BAD_REQUEST,
                "unsupported_version",
                e.to_string(),
            ),
            E::Stale => Self::conflict("stale", e.to_string()),
            E::Tampered => Self::conflict("tampered", e.to_string()),
            _ => Self::malformed(e.to_string()),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = json!({"error": self.code, "message": self.message});
        if let Some(t) = self.server_time {
            body["server_time"] = t.into();
        }
        let mut response = (self.status, Json(body)).into_response();
        if let Some(seconds) = self.retry_after {
            response
                .headers_mut()
                .insert("retry-after", seconds.to_string().parse().expect("digits"));
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt as _;

    #[tokio::test]
    async fn renders_code_and_message() {
        let e = ApiError::new(StatusCode::BAD_REQUEST, "malformed", "bad JSON");
        let response = e.into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body, json!({"error": "malformed", "message": "bad JSON"}));
    }
}
