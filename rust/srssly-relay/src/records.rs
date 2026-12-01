//! Sync records, as "Sync records" in `docs/sync-protocol.md` specifies.
//! The relay never looks inside a body.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use rusqlite::{OptionalExtension as _, params};
use serde::{Deserialize, Serialize};
use srssly_keys::AccountId;

use crate::accounts::sql_int;
use crate::b64::B64Bytes;
use crate::{ApiError, Relay, Signed};

pub const MAX_WRITES: usize = 200;
/// A body is empty (a tombstone) or exactly one of these sizes.
pub const BODY_SIZES: [usize; 3] = [256, 1024, 4096];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    writes: Vec<Write>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Write {
    id: B64Bytes<32>,
    expected_version: u64,
    body: B64Bytes,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Outcome {
    Ok {
        id: B64Bytes<32>,
        version: u64,
    },
    Conflict {
        id: B64Bytes<32>,
        version: u64,
        body: B64Bytes,
    },
}

/// `POST /v1/records`: compare-and-swap writes, each succeeding or failing
/// on its own, in one transaction.
pub async fn write(
    State(relay): State<Arc<Relay>>,
    signed: Signed,
) -> Result<Json<serde_json::Value>, ApiError> {
    signed.verify_stored(&relay)?;
    let batch: Batch =
        serde_json::from_slice(&signed.body).map_err(|e| ApiError::malformed(e.to_string()))?;
    if batch.writes.len() > MAX_WRITES {
        return Err(ApiError::malformed("too many writes"));
    }
    if let Some(w) = batch.writes.iter().find(|w| !valid_size(w.body.0.len())) {
        return Err(ApiError::malformed(format!(
            "body of {} bytes",
            w.body.0.len()
        )));
    }
    let now = sql_int((relay.now)())?;
    let mut conn = relay.store.conn();
    let tx = conn.transaction()?;
    let mut results = Vec::with_capacity(batch.writes.len());
    for w in batch.writes {
        results.push(apply(&tx, &signed.account, w, now)?);
    }
    tx.commit()?;
    Ok(Json(serde_json::json!({ "results": results })))
}

fn valid_size(len: usize) -> bool {
    len == 0 || BODY_SIZES.contains(&len)
}

fn apply(
    tx: &rusqlite::Transaction,
    account: &AccountId,
    w: Write,
    now: i64,
) -> Result<Outcome, ApiError> {
    let account = account.as_bytes();
    let current: Option<(i64, Vec<u8>)> = tx
        .query_row(
            "SELECT version, body FROM records WHERE account_id = ?1 AND record_id = ?2",
            params![account, w.id.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (version, body) = current.unwrap_or((0, Vec::new()));
    let version = version as u64;
    if version != 0 && body == w.body.0 {
        // A retry whose response was lost.
        return Ok(Outcome::Ok { id: w.id, version });
    }
    if version != w.expected_version {
        let body = B64Bytes(body);
        return Ok(Outcome::Conflict {
            id: w.id,
            version,
            body,
        });
    }
    let next: i64 = tx.query_row(
        "UPDATE accounts SET sequence = sequence + 1,
             record_bytes = record_bytes + ?2 - ?3
         WHERE account_id = ?1 RETURNING sequence",
        params![account, w.body.0.len() as i64, body.len() as i64],
        |r| r.get(0),
    )?;
    tx.execute(
        "INSERT INTO records (account_id, record_id, version, body, written)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT DO UPDATE SET version = ?3, body = ?4, written = ?5",
        params![account, w.id.0, next, w.body.0, now],
    )?;
    Ok(Outcome::Ok {
        id: w.id,
        version: next as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Registration;
    use crate::testing::{TestRelay, send};
    use axum::http::StatusCode;
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
    use serde_json::{Value, json};
    use srssly_keys::RootSecret;

    fn id(n: u8) -> String {
        B64.encode([n; 32])
    }

    fn body(fill: u8, len: usize) -> String {
        B64.encode(vec![fill; len])
    }

    struct Account {
        t: TestRelay,
        keys: srssly_keys::AccountKeys,
        root: RootSecret,
    }

    impl Account {
        async fn new() -> Self {
            let t = TestRelay::new(Registration::Open);
            let (keys, root) = t.account().await;
            Self { t, keys, root }
        }

        async fn write(&self, writes: Value) -> (StatusCode, Value) {
            let body = json!({ "writes": writes }).to_string();
            let request = self.t.signed(
                "POST",
                "/v1/records",
                &self.keys.account_id,
                &self.root,
                &body,
            );
            send(&self.t.app, request).await
        }

        fn record_bytes(&self) -> i64 {
            let conn = self.t.relay.store.conn();
            conn.query_row("SELECT record_bytes FROM accounts", [], |r| r.get(0))
                .unwrap()
        }
    }

    #[tokio::test]
    async fn writes_take_the_next_sequence_number() {
        let a = Account::new().await;
        let (status, json) = a
            .write(json!([
                {"id": id(1), "expected_version": 0, "body": body(1, 256)},
                {"id": id(2), "expected_version": 0, "body": body(2, 1024)},
                {"id": id(1), "expected_version": 1, "body": body(3, 4096)},
            ]))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            json["results"],
            json!([
                {"id": id(1), "status": "ok", "version": 1},
                {"id": id(2), "status": "ok", "version": 2},
                {"id": id(1), "status": "ok", "version": 3},
            ])
        );
        assert_eq!(a.record_bytes(), 1024 + 4096);
        // A tombstone frees its bytes.
        let (_, json) = a
            .write(json!([{"id": id(2), "expected_version": 2, "body": ""}]))
            .await;
        assert_eq!(json["results"][0]["version"], 4);
        assert_eq!(a.record_bytes(), 4096);
    }

    #[tokio::test]
    async fn a_stale_write_gets_the_current_body() {
        let a = Account::new().await;
        a.write(json!([{"id": id(1), "expected_version": 0, "body": body(1, 256)}]))
            .await;
        let (_, json) = a
            .write(json!([
                {"id": id(1), "expected_version": 0, "body": body(2, 256)},
                {"id": id(2), "expected_version": 5, "body": body(2, 256)},
                // The first write again, as a retry after a lost response.
                {"id": id(1), "expected_version": 0, "body": body(1, 256)},
            ]))
            .await;
        assert_eq!(
            json["results"],
            json!([
                {"id": id(1), "status": "conflict", "version": 1, "body": body(1, 256)},
                {"id": id(2), "status": "conflict", "version": 0, "body": ""},
                {"id": id(1), "status": "ok", "version": 1},
            ])
        );
    }

    #[tokio::test]
    async fn a_bad_write_fails_the_whole_batch() {
        let a = Account::new().await;
        let (status, json) = a
            .write(json!([
                {"id": id(1), "expected_version": 0, "body": body(1, 256)},
                {"id": id(2), "expected_version": 0, "body": body(1, 300)},
            ]))
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::BAD_REQUEST, &json!("malformed"))
        );
        let short_id = json!([{"id": "AAAA", "expected_version": 0, "body": ""}]);
        assert_eq!(a.write(short_id).await.1["error"], "malformed");
        let many: Vec<_> = (0..=MAX_WRITES)
            .map(|i| json!({"id": id(i as u8), "expected_version": 0, "body": ""}))
            .collect();
        assert_eq!(a.write(json!(many)).await.1["error"], "malformed");
        assert_eq!(a.record_bytes(), 0);
        let (_, json) = a
            .write(json!([{"id": id(1), "expected_version": 0, "body": body(1, 256)}]))
            .await;
        assert_eq!(json["results"][0]["version"], 1, "nothing was written");
    }

    #[tokio::test]
    async fn accounts_dont_see_each_others_records() {
        let a = Account::new().await;
        let (other, other_root) = a.t.account().await;
        a.write(json!([{"id": id(1), "expected_version": 0, "body": body(1, 256)}]))
            .await;
        let write = json!({"writes": [{"id": id(1), "expected_version": 0, "body": body(2, 256)}]});
        let request = a.t.signed(
            "POST",
            "/v1/records",
            &other.account_id,
            &other_root,
            &write.to_string(),
        );
        let (_, json) = send(&a.t.app, request).await;
        assert_eq!(
            json["results"][0],
            json!({"id": id(1), "status": "ok", "version": 1})
        );
    }
}
