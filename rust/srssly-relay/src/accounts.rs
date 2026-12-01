//! Account creation and the key record, as "Account key record" in
//! `docs/sync-protocol.md` specifies.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use rusqlite::{Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Value, json};
use srssly_keys::{AccountId, AccountKeys};

use crate::{ApiError, Authed, Registration, Relay, Signed};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateAccount<'a> {
    #[serde(borrow)]
    keys: &'a RawValue,
    /// App Attest or Play Integrity. Optional; not checked yet.
    #[allow(dead_code)]
    attestation: Option<Value>,
}

/// `POST /v1/accounts`: signed with the new record's own auth key.
pub async fn create(
    State(relay): State<Arc<Relay>>,
    signed: Signed,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    // The key to check the signature with is in the body.
    let body: CreateAccount = serde_json::from_slice(signed.unverified_body())
        .map_err(|e| ApiError::malformed(e.to_string()))?;
    // Stored exactly as received, so clients see the bytes that were signed.
    let json = body.keys.get();
    let keys = AccountKeys::from_json(json)?;
    let authed = signed.verify(&relay, &keys.auth_public_key)?;
    if keys.account_id != *authed.account() {
        return Err(ApiError::unauthorized());
    }
    let known = keys.verify_self_signed()?;
    if relay.config.registration == Registration::Closed {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "registration_closed",
            "this relay isn't taking new accounts",
        ));
    }
    let mut conn = relay.store.conn();
    let tx = conn.transaction()?;
    let inserted = tx.execute(
        "INSERT INTO accounts (account_id, keys, revision, known_epoch, created)
         VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING",
        params![
            keys.account_id.as_bytes(),
            json,
            sql_int(keys.revision)?,
            serde_json::to_string(&known).expect("KnownEpoch serializes"),
            sql_int((relay.now)())?,
        ],
    )?;
    if inserted == 0 {
        return Err(ApiError::conflict("account_exists", "account ID taken"));
    }
    index(&tx, &keys.account_id, &keys)?;
    tx.commit()?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"revision": keys.revision})),
    ))
}

/// A stored key record, with the account ID for the unsigned lookups.
#[derive(Serialize)]
pub struct StoredKeys {
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<String>,
    revision: u64,
    keys: Box<RawValue>,
}

/// `GET /v1/account/keys`.
pub async fn get_keys(
    State(relay): State<Arc<Relay>>,
    authed: Authed,
) -> Result<Json<StoredKeys>, ApiError> {
    let conn = relay.store.conn();
    let found = load(&conn, "WHERE account_id = ?1", authed.account().as_bytes())?;
    let mut stored = found.ok_or_else(ApiError::unauthorized)?;
    stored.account = None;
    Ok(Json(stored))
}

/// `GET /v1/passkeys/{credential hash}` and `GET /v1/recovery/{lookup ID}`,
/// unsigned: both look up the same index.
pub async fn lookup(
    State(relay): State<Arc<Relay>>,
    Path(lookup): Path<String>,
) -> Result<Json<StoredKeys>, ApiError> {
    let lookup = B64.decode(&lookup).ok().filter(|l| l.len() == 32);
    let lookup = lookup.ok_or_else(|| ApiError::malformed("expected 32 bytes, base64url"))?;
    let conn = relay.store.conn();
    let condition = "WHERE account_id = (SELECT account_id FROM lookups WHERE lookup = ?1)";
    let found = load(&conn, condition, &lookup)?;
    found
        .map(Json)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such account"))
}

fn load(
    conn: &rusqlite::Connection,
    condition: &str,
    param: &[u8],
) -> Result<Option<StoredKeys>, ApiError> {
    let sql = format!("SELECT account_id, revision, keys FROM accounts {condition}");
    let mut query = conn.prepare(&sql)?;
    let mut rows = query.query([param])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let account: Vec<u8> = row.get(0)?;
    let revision: i64 = row.get(1)?;
    let keys = RawValue::from_string(row.get(2)?).map_err(|e| {
        eprintln!("srssly-relay: stored key record isn't JSON: {e}");
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "internal error",
        )
    })?;
    Ok(Some(StoredKeys {
        account: Some(B64.encode(account)),
        revision: revision as u64,
        keys,
    }))
}

/// SQLite integers are signed.
pub fn sql_int(n: u64) -> Result<i64, ApiError> {
    i64::try_from(n).map_err(|_| ApiError::malformed("number out of range"))
}

/// Replaces `account`'s lookup index entries with `keys`' credential hashes
/// and recovery lookup ID. An entry another account owns is
/// `duplicate_lookup`.
pub fn index(tx: &Transaction, account: &AccountId, keys: &AccountKeys) -> Result<(), ApiError> {
    tx.execute(
        "DELETE FROM lookups WHERE account_id = ?1",
        [account.as_bytes()],
    )?;
    let passkeys = keys
        .passkeys
        .iter()
        .map(|p| *p.credential_id_hash.as_bytes());
    let recovery = keys.recovery.iter().map(|r| r.lookup_id);
    let mut insert = tx.prepare("INSERT INTO lookups VALUES (?1, ?2) ON CONFLICT DO NOTHING")?;
    for lookup in passkeys.chain(recovery) {
        if insert.execute(params![lookup, account.as_bytes()])? == 0 {
            return Err(ApiError::conflict(
                "duplicate_lookup",
                "a passkey or recovery key belongs to another account",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestRelay, send};
    use axum::body::Body;
    use axum::extract::Request;
    use srssly_keys::{RootSecret, SoftPasskey};

    fn new_account() -> (AccountKeys, RootSecret) {
        AccountKeys::create(&SoftPasskey::generate(), "phone").unwrap()
    }

    fn create_body(keys: &AccountKeys) -> String {
        format!(r#"{{"keys": {}}}"#, keys.to_json())
    }

    /// Creates `keys`' account on `t`.
    pub(crate) async fn create(t: &TestRelay, keys: &AccountKeys, root: &RootSecret) {
        let request = t.signed(
            "POST",
            "/v1/accounts",
            &keys.account_id,
            root,
            &create_body(keys),
        );
        assert_eq!(send(&t.app, request).await.0, StatusCode::CREATED);
    }

    #[tokio::test]
    async fn finds_the_record_by_passkey_recovery_key_or_signature() {
        let t = TestRelay::new(Registration::Open);
        let (mut keys, root) = new_account();
        let recovery = keys.set_recovery_key(&root).unwrap();
        create(&t, &keys, &root).await;
        let get = |path: String| Request::get(path).body(Body::empty()).unwrap();
        let expected = json!({
            "account": keys.account_id.to_string(),
            "revision": 2,
            "keys": serde_json::from_str::<Value>(&keys.to_json()).unwrap(),
        });

        let hash = keys.passkeys[0].credential_id_hash.to_base64url();
        let found = send(&t.app, get(format!("/v1/passkeys/{hash}"))).await;
        assert_eq!(found, (StatusCode::OK, expected.clone()));
        let lookup_id = B64.encode(recovery.lookup_id());
        let found = send(&t.app, get(format!("/v1/recovery/{lookup_id}"))).await;
        assert_eq!(found, (StatusCode::OK, expected.clone()));

        let request = t.signed("GET", "/v1/account/keys", &keys.account_id, &root, "");
        let (status, json) = send(&t.app, request).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            (&json["revision"], &json["keys"]),
            (&expected["revision"], &expected["keys"])
        );
        assert_eq!(json.get("account"), None);

        let missing = send(&t.app, get(format!("/v1/passkeys/{}", B64.encode([0; 32])))).await;
        assert_eq!(missing.1["error"], "not_found");
        let short = send(&t.app, get("/v1/recovery/AAAA".into())).await;
        assert_eq!(short.1["error"], "malformed");
    }

    #[tokio::test]
    async fn reading_keys_needs_the_accounts_signature() {
        let t = TestRelay::new(Registration::Open);
        let (keys, root) = new_account();
        create(&t, &keys, &root).await;
        let other = RootSecret::generate();
        let request = t.signed("GET", "/v1/account/keys", &keys.account_id, &other, "");
        assert_eq!(send(&t.app, request).await.1["error"], "unauthorized");
    }

    #[tokio::test]
    async fn creates_an_account_and_indexes_it() {
        let t = TestRelay::new(Registration::Open);
        let (mut keys, root) = new_account();
        keys.set_recovery_key(&root).unwrap();
        let body = create_body(&keys);
        let request = t.signed("POST", "/v1/accounts", &keys.account_id, &root, &body);
        let (status, json) = send(&t.app, request).await;
        assert_eq!(
            (status, json),
            (StatusCode::CREATED, json!({"revision": 2}))
        );

        {
            let conn = t.relay.store.conn();
            let stored: String = conn
                .query_row("SELECT keys FROM accounts", [], |r| r.get(0))
                .unwrap();
            assert_eq!(stored, keys.to_json());
            let lookups: i64 = conn
                .query_row("SELECT count(*) FROM lookups", [], |r| r.get(0))
                .unwrap();
            assert_eq!(lookups, 2);
        }

        // Again, with a fresh nonce: the ID is taken.
        let again = t.signed("POST", "/v1/accounts", &keys.account_id, &root, &body);
        let (status, json) = send(&t.app, again).await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("account_exists"))
        );
    }

    #[tokio::test]
    async fn refuses_records_that_dont_vouch_for_themselves() {
        let t = TestRelay::new(Registration::Open);
        let (keys, root) = new_account();
        // Signed by the request's key, but for another account's record.
        let (other, _) = new_account();
        let request = t.signed(
            "POST",
            "/v1/accounts",
            &keys.account_id,
            &root,
            &create_body(&other),
        );
        assert_eq!(send(&t.app, request).await.1["error"], "unauthorized");
        // A record the relay (or anyone without the root) edited.
        let mut edited = keys.clone();
        edited.passkeys[0].label = "edited".into();
        let request = t.signed(
            "POST",
            "/v1/accounts",
            &keys.account_id,
            &root,
            &create_body(&edited),
        );
        assert_eq!(send(&t.app, request).await.1["error"], "tampered");
        let request = t.signed(
            "POST",
            "/v1/accounts",
            &keys.account_id,
            &root,
            r#"{"keys": {}, "x": 1}"#,
        );
        assert_eq!(send(&t.app, request).await.1["error"], "malformed");
    }

    #[tokio::test]
    async fn a_closed_relay_refuses_sign_up() {
        let t = TestRelay::new(Registration::Closed);
        let (keys, root) = new_account();
        let request = t.signed(
            "POST",
            "/v1/accounts",
            &keys.account_id,
            &root,
            &create_body(&keys),
        );
        let (status, json) = send(&t.app, request).await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::FORBIDDEN, &json!("registration_closed"))
        );
    }

    #[tokio::test]
    async fn a_passkey_can_belong_to_one_account() {
        let t = TestRelay::new(Registration::Open);
        let passkey = SoftPasskey::generate();
        for expected in [StatusCode::CREATED, StatusCode::CONFLICT] {
            let (keys, root) = AccountKeys::create(&passkey, "shared").unwrap();
            let body = create_body(&keys);
            let request = t.signed("POST", "/v1/accounts", &keys.account_id, &root, &body);
            let (status, json) = send(&t.app, request).await;
            assert_eq!(status, expected, "{json}");
        }
        let accounts: i64 = t
            .relay
            .store
            .conn()
            .query_row("SELECT count(*) FROM accounts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(accounts, 1, "the refused account was rolled back");
    }
}
