//! Account creation and the key record, as "Account key record" in
//! `docs/sync-protocol.md` specifies.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use rusqlite::{Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Value, json};
use srssly_keys::{AccountId, AccountKeys, KnownEpoch};

use crate::b64::B64Bytes;
use crate::limits::{Bucket, ClientIp};
use crate::store::invite_hash;
use crate::{ApiError, Authed, Registration, Relay, Signed};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateAccount<'a> {
    #[serde(borrow)]
    keys: &'a RawValue,
    /// App Attest or Play Integrity. Optional; not checked yet.
    #[allow(dead_code)]
    attestation: Option<Value>,
    /// A token from `srssly-relay invite`, when registration is by invite.
    invite: Option<B64Bytes>,
}

/// `POST /v1/accounts`: signed with the new record's own auth key.
pub async fn create(
    State(relay): State<Arc<Relay>>,
    ClientIp(ip): ClientIp,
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
    let closed = || {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "registration_closed",
            "this relay isn't taking new accounts",
        )
    };
    if relay.config.registration == Registration::Closed {
        return Err(closed());
    }
    relay.rate_limit(Bucket::SignUp(ip))?;
    let mut conn = relay.store.conn();
    let tx = conn.transaction()?;
    if relay.config.registration == Registration::Invite {
        // Used up only if the account is created: a failure rolls it back.
        let token = body.invite.ok_or_else(closed)?;
        let used = tx.execute(
            "DELETE FROM invites WHERE token_hash = ?1",
            [invite_hash(&token.0)],
        )?;
        if used == 0 {
            return Err(closed());
        }
    }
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PutKeys<'a> {
    #[serde(borrow)]
    keys: &'a RawValue,
}

/// `PUT /v1/account/keys`: replaces the record with one that descends from
/// it. Signed by the stored record's auth key or the new one's, so a device
/// can push back a rotation that a restored relay lost.
pub async fn put_keys(
    State(relay): State<Arc<Relay>>,
    headers: HeaderMap,
    signed: Signed,
) -> Result<Json<Value>, ApiError> {
    let if_match = headers.get("if-match").and_then(|v| v.to_str().ok());
    let if_match: u64 = if_match
        .and_then(|v| v.trim_matches('"').parse().ok())
        .ok_or_else(|| ApiError::malformed("If-Match must name a revision"))?;
    // Read unverified to find the keys to check the signature with: the
    // stored record's, or for a device that only has the new root, the new one's.
    let body: PutKeys = serde_json::from_slice(signed.unverified_body())
        .map_err(|e| ApiError::malformed(e.to_string()))?;
    let json = body.keys.get();
    let keys = AccountKeys::from_json(json)?;
    if keys.account_id != *signed.unverified_account() {
        return Err(ApiError::unauthorized());
    }
    let mut conn = relay.store.conn();
    let tx = conn.transaction()?;
    let stored = tx.query_row(
        "SELECT revision, known_epoch FROM accounts WHERE account_id = ?1",
        [signed.unverified_account().as_bytes()],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
    );
    let (revision, known) = match stored {
        Err(rusqlite::Error::QueryReturnedNoRows) => return Err(ApiError::unauthorized()),
        stored => stored?,
    };
    let known: KnownEpoch = serde_json::from_str(&known).map_err(|e| {
        eprintln!("srssly-relay: stored KnownEpoch: {e}");
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "internal error",
        )
    })?;
    let authed = match signed.verify(&relay, &known.auth_public_key) {
        Ok(authed) => authed,
        Err(_) => signed.verify(&relay, &keys.auth_public_key)?,
    };
    if sql_int(if_match)? != revision {
        return Err(ApiError::conflict(
            "conflict",
            "the record changed; fetch it again",
        ));
    }
    if keys.revision <= known.revision {
        return Err(ApiError::conflict("stale", "the revision must go up"));
    }
    let next = keys.verify_successor(&known)?;
    tx.execute(
        "UPDATE accounts SET keys = ?2, revision = ?3, known_epoch = ?4 WHERE account_id = ?1",
        params![
            authed.account().as_bytes(),
            json,
            sql_int(keys.revision)?,
            serde_json::to_string(&next).expect("KnownEpoch serializes"),
        ],
    )?;
    index(&tx, authed.account(), &keys)?;
    tx.commit()?;
    Ok(Json(json!({"revision": keys.revision})))
}

/// `DELETE /v1/account`: the account, its records and its index entries.
pub async fn delete(
    State(relay): State<Arc<Relay>>,
    authed: Authed,
) -> Result<StatusCode, ApiError> {
    relay.store.conn().execute(
        "DELETE FROM accounts WHERE account_id = ?1",
        [authed.account().as_bytes()],
    )?;
    Ok(StatusCode::NO_CONTENT)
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
    ClientIp(ip): ClientIp,
    Path(lookup): Path<String>,
) -> Result<Json<StoredKeys>, ApiError> {
    relay.rate_limit(Bucket::Unsigned(ip))?;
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

    fn put(t: &TestRelay, keys: &AccountKeys, signer: &RootSecret, if_match: u64) -> Request {
        let body = format!(r#"{{"keys": {}}}"#, keys.to_json());
        let mut request = t.signed("PUT", "/v1/account/keys", &keys.account_id, signer, &body);
        let value = if_match.to_string().parse().unwrap();
        request.headers_mut().insert("if-match", value);
        request
    }

    #[tokio::test]
    async fn updates_the_record_and_its_index() {
        let t = TestRelay::new(Registration::Open);
        let (mut keys, root) = new_account();
        create(&t, &keys, &root).await;
        let b = SoftPasskey::generate();
        keys.add_passkey(&root, &b, "b").unwrap();
        let (status, json) = send(&t.app, put(&t, &keys, &root, 1)).await;
        assert_eq!((status, json), (StatusCode::OK, json!({"revision": 2})));
        let hash = keys.passkeys[1].credential_id_hash.to_base64url();
        let get = Request::get(format!("/v1/passkeys/{hash}"))
            .body(Body::empty())
            .unwrap();
        assert_eq!(send(&t.app, get).await.1["revision"], 2);

        // Rotation, pushed with the new root's key; then the old key is out.
        let new_root = keys.rotate(&root).unwrap();
        let (status, _) = send(&t.app, put(&t, &keys, &new_root, 2)).await;
        assert_eq!(status, StatusCode::OK);
        let old = t.signed("GET", "/v1/account/keys", &keys.account_id, &root, "");
        assert_eq!(send(&t.app, old).await.1["error"], "unauthorized");
    }

    #[tokio::test]
    async fn refuses_conflicting_stale_and_forked_records() {
        let t = TestRelay::new(Registration::Open);
        let (keys, root) = new_account();
        create(&t, &keys, &root).await;
        let error = |r: Request| async { send(&t.app, r).await.1["error"].clone() };

        let mut changed = keys.clone();
        changed
            .add_passkey(&root, &SoftPasskey::generate(), "b")
            .unwrap();
        assert_eq!(error(put(&t, &changed, &root, 7)).await, "conflict");
        assert_eq!(error(put(&t, &keys, &root, 1)).await, "stale");
        let mut edited = changed.clone();
        edited.passkeys[1].label = "relay's".into();
        assert_eq!(error(put(&t, &edited, &root, 1)).await, "tampered");
        // Signed by neither the stored nor the uploaded record's key.
        let stranger = RootSecret::generate();
        assert_eq!(error(put(&t, &changed, &stranger, 1)).await, "unauthorized");
        let mut no_match = put(&t, &changed, &root, 1);
        no_match.headers_mut().remove("if-match");
        assert_eq!(error(no_match).await, "malformed");
    }

    #[tokio::test]
    async fn a_passkey_on_another_account_isnt_added() {
        let t = TestRelay::new(Registration::Open);
        let shared = SoftPasskey::generate();
        let (other, other_root) = AccountKeys::create(&shared, "other").unwrap();
        create(&t, &other, &other_root).await;
        let (mut keys, root) = new_account();
        create(&t, &keys, &root).await;
        keys.add_passkey(&root, &shared, "shared").unwrap();
        let (status, json) = send(&t.app, put(&t, &keys, &root, 1)).await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("duplicate_lookup"))
        );
        let read = t.signed("GET", "/v1/account/keys", &keys.account_id, &root, "");
        assert_eq!(send(&t.app, read).await.1["revision"], 1);
    }

    #[tokio::test]
    async fn deleting_an_account_frees_its_passkeys() {
        let t = TestRelay::new(Registration::Open);
        let passkey = SoftPasskey::generate();
        let (keys, root) = AccountKeys::create(&passkey, "a").unwrap();
        create(&t, &keys, &root).await;
        let request = t.signed("DELETE", "/v1/account", &keys.account_id, &root, "");
        assert_eq!(send(&t.app, request).await.0, StatusCode::NO_CONTENT);
        let request = t.signed("GET", "/v1/account/keys", &keys.account_id, &root, "");
        assert_eq!(send(&t.app, request).await.1["error"], "unauthorized");
        // The passkey can start a new account.
        let (again, again_root) = AccountKeys::create(&passkey, "a").unwrap();
        create(&t, &again, &again_root).await;
    }

    #[tokio::test]
    async fn an_invite_is_good_for_one_account() {
        let t = TestRelay::new(Registration::Invite);
        let token = t.relay.store.new_invite(0).unwrap();
        let sign_up = |keys: &AccountKeys, root: &RootSecret, invite: Option<&str>| {
            let mut body: Value = serde_json::from_str(&create_body(keys)).unwrap();
            if let Some(invite) = invite {
                body["invite"] = invite.into();
            }
            t.signed(
                "POST",
                "/v1/accounts",
                &keys.account_id,
                root,
                &body.to_string(),
            )
        };
        let (a, a_root) = new_account();
        let error = |r| async { send(&t.app, r).await.1["error"].clone() };
        assert_eq!(
            error(sign_up(&a, &a_root, None)).await,
            "registration_closed"
        );
        assert_eq!(
            error(sign_up(&a, &a_root, Some("AAAA"))).await,
            "registration_closed"
        );
        // A sign-up that fails for another reason keeps the token.
        let mut edited = a.clone();
        edited.passkeys[0].label = "x".into();
        assert_eq!(
            error(sign_up(&edited, &a_root, Some(&token))).await,
            "tampered"
        );
        let (status, _) = send(&t.app, sign_up(&a, &a_root, Some(&token))).await;
        assert_eq!(status, StatusCode::CREATED);
        let (b, b_root) = new_account();
        assert_eq!(
            error(sign_up(&b, &b_root, Some(&token))).await,
            "registration_closed"
        );
    }
}
