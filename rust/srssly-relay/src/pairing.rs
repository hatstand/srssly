//! QR-code pairing mailboxes, as "Pairing" in `docs/sync-protocol.md`
//! specifies: a new device makes a mailbox, an existing device drops one
//! sealed payload in, and the new device collects it once.

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension as _, params};
use serde::Deserialize;
use serde_json::json;

use crate::accounts::sql_int;
use crate::b64::B64Bytes;
use crate::limits::{Bucket, ClientIp};
use crate::{ApiError, Relay, Signed};

/// How long a mailbox lives.
pub const MAILBOX_TTL: Duration = Duration::from_secs(600);
pub const MAX_SEALED: usize = 4096;

/// `POST /v1/pairing`, unsigned.
pub async fn open(
    State(relay): State<Arc<Relay>>,
    ClientIp(ip): ClientIp,
) -> Result<(StatusCode, Json<serde_json::Value>), ApiError> {
    relay.rate_limit(Bucket::Unsigned(ip))?;
    let mailbox: [u8; 16] = crate::random_bytes();
    let expires = sql_int((relay.now)() + MAILBOX_TTL.as_secs())?;
    relay.store.conn().execute(
        "INSERT INTO pairing (mailbox, sealed, expires) VALUES (?1, NULL, ?2)",
        params![mailbox, expires],
    )?;
    let mailbox = B64Bytes::<16>(mailbox.to_vec());
    Ok((StatusCode::CREATED, Json(json!({ "mailbox": mailbox }))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Drop {
    sealed: B64Bytes,
}

/// `PUT /v1/pairing/{mailbox}`, signed by an existing device: one payload.
pub async fn put(
    State(relay): State<Arc<Relay>>,
    Path(mailbox): Path<String>,
    signed: Signed,
) -> Result<StatusCode, ApiError> {
    signed.verify_stored(&relay)?;
    let mailbox = parse(&mailbox)?;
    let drop: Drop =
        serde_json::from_slice(&signed.body).map_err(|e| ApiError::malformed(e.to_string()))?;
    if drop.sealed.0.is_empty() || drop.sealed.0.len() > MAX_SEALED {
        return Err(ApiError::malformed("sealed payload size"));
    }
    let now = sql_int((relay.now)())?;
    let conn = relay.store.conn();
    let current: Option<Option<Vec<u8>>> = conn
        .query_row(
            "SELECT sealed FROM pairing WHERE mailbox = ?1 AND expires > ?2",
            params![mailbox.0, now],
            |r| r.get(0),
        )
        .optional()?;
    match current {
        None => Err(not_found()),
        Some(Some(_)) => Err(ApiError::conflict(
            "mailbox_full",
            "someone got there first",
        )),
        Some(None) => {
            conn.execute(
                "UPDATE pairing SET sealed = ?2 WHERE mailbox = ?1",
                params![mailbox.0, drop.sealed.0],
            )?;
            Ok(StatusCode::NO_CONTENT)
        }
    }
}

/// `GET /v1/pairing/{mailbox}`, unsigned: the payload once, then the
/// mailbox is gone; 204 while it's empty.
pub async fn get(
    State(relay): State<Arc<Relay>>,
    ClientIp(ip): ClientIp,
    Path(mailbox): Path<String>,
) -> Result<Response, ApiError> {
    relay.rate_limit(Bucket::Unsigned(ip))?;
    let mailbox = parse(&mailbox)?;
    let now = sql_int((relay.now)())?;
    let conn = relay.store.conn();
    let current: Option<Option<Vec<u8>>> = conn
        .query_row(
            "SELECT sealed FROM pairing WHERE mailbox = ?1 AND expires > ?2",
            params![mailbox.0, now],
            |r| r.get(0),
        )
        .optional()?;
    match current {
        None => Err(not_found()),
        Some(None) => Ok(StatusCode::NO_CONTENT.into_response()),
        Some(Some(sealed)) => {
            conn.execute("DELETE FROM pairing WHERE mailbox = ?1", [&mailbox.0])?;
            Ok(Json(json!({ "sealed": B64Bytes::<0>(sealed) })).into_response())
        }
    }
}

fn parse(mailbox: &str) -> Result<B64Bytes<16>, ApiError> {
    serde_json::from_value(json!(mailbox)).map_err(|e| ApiError::malformed(e.to_string()))
}

fn not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such mailbox")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Registration;
    use crate::testing::{TestRelay, send};
    use axum::body::Body;
    use axum::extract::Request;

    fn unsigned(method: &str, path: &str) -> Request {
        Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .unwrap()
    }

    #[tokio::test]
    async fn a_mailbox_delivers_one_payload_once() {
        let t = TestRelay::new(Registration::Open);
        let (keys, root) = t.account().await;
        let (status, json) = send(&t.app, unsigned("POST", "/v1/pairing")).await;
        assert_eq!(status, StatusCode::CREATED);
        let path = format!("/v1/pairing/{}", json["mailbox"].as_str().unwrap());

        assert_eq!(
            send(&t.app, unsigned("GET", &path)).await.0,
            StatusCode::NO_CONTENT
        );
        let drop = json!({"sealed": "c2VhbGVk"}).to_string();
        let put = |body: &str| t.signed("PUT", &path, &keys.account_id, &root, body);
        assert_eq!(send(&t.app, put(&drop)).await.0, StatusCode::NO_CONTENT);
        let second = send(&t.app, put(&json!({"sealed": "b3RoZXI"}).to_string())).await;
        assert_eq!(
            (second.0, &second.1["error"]),
            (StatusCode::CONFLICT, &json!("mailbox_full"))
        );

        let (status, json) = send(&t.app, unsigned("GET", &path)).await;
        assert_eq!(
            (status, json),
            (StatusCode::OK, json!({"sealed": "c2VhbGVk"}))
        );
        let gone = send(&t.app, unsigned("GET", &path)).await;
        assert_eq!(gone.1["error"], "not_found");
    }

    #[tokio::test]
    async fn mailboxes_expire_and_need_a_signed_drop() {
        let t = TestRelay::new(Registration::Open);
        let (keys, root) = t.account().await;
        let (_, json) = send(&t.app, unsigned("POST", "/v1/pairing")).await;
        let path = format!("/v1/pairing/{}", json["mailbox"].as_str().unwrap());
        let drop = json!({"sealed": "c2VhbGVk"}).to_string();

        let mut stranger = t.signed("PUT", &path, &keys.account_id, &root, &drop);
        stranger.headers_mut().remove("srssly-signature");
        assert_eq!(send(&t.app, stranger).await.1["error"], "unauthorized");
        let too_big = json!({"sealed": B64Bytes::<0>(vec![0; MAX_SEALED + 1])}).to_string();
        let request = t.signed("PUT", &path, &keys.account_id, &root, &too_big);
        assert_eq!(send(&t.app, request).await.1["error"], "malformed");

        t.relay
            .store
            .conn()
            .execute("UPDATE pairing SET expires = 0", [])
            .unwrap();
        let request = t.signed("PUT", &path, &keys.account_id, &root, &drop);
        assert_eq!(send(&t.app, request).await.1["error"], "not_found");
        assert_eq!(
            send(&t.app, unsigned("GET", &path)).await.1["error"],
            "not_found"
        );
        let bad = send(&t.app, unsigned("GET", "/v1/pairing/AAAA")).await;
        assert_eq!(bad.1["error"], "malformed");
    }
}
