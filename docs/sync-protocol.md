# Srssly sync protocol, version 1

The relay (`rust/srssly-relay`, not yet written) stores each account's key record and its
encrypted sync records. It sees ciphertext, public keys, sizes and timing, nothing else. All
merging happens on the clients. Design and rationale:
[Srssly sync server design](https://claude.ai/artifact/Xz3XzqpJKzU6gdPiYMwfLo).

The production relay is `https://srssly.purplehatstands.com`. That host is also the WebAuthn
relying-party ID, so it serves `/.well-known/apple-app-site-association` (`webcredentials`) and
`/.well-known/assetlinks.json` beside `/v1`.

## Conventions

- Bodies are JSON (`application/json`). Unknown fields are refused.
- Binary values are unpadded base64url strings, as in `srssly-keys`.
- **Transcript**: a domain label then fields, each written as its length (u32, big-endian)
  followed by its bytes. This is `srssly-keys`' `Transcript`; every signature and MAC below
  covers one.
- Integers inside transcripts are big-endian: `u32` 4 bytes, `u64` 8 bytes.
- Errors are a non-2xx status with `{"error": "<code>", "message": "<text>"}`. Clients act on
  `error`, never on `message`. Codes are listed at the end.

## Signed requests

Every request except the four marked *unsigned* carries:

| Header | Value |
| --- | --- |
| `Srssly-Account` | account ID, 16 bytes |
| `Srssly-Time` | Unix time in seconds, decimal |
| `Srssly-Nonce` | 16 random bytes, new for every request including retries |
| `Srssly-Signature` | 64-byte Ed25519 signature |

The signature is `AuthKey::sign_relay_request(request)`, that is Ed25519 by the current
epoch's auth key over the transcript `"srssly/v3/relay-auth"`, `request`. `request` is itself
the transcript:

```
"srssly/v4/request"
method            ASCII, upper case, e.g. "POST"
origin            the relay's origin, e.g. "https://srssly.purplehatstands.com"
path and query    exactly as sent, e.g. "/v1/changes?cursor=AQ&limit=500"
account ID        16 bytes
time              u64
nonce             16 bytes
body hash         SHA-256 of the body bytes (of the empty string when there is none)
```

`srssly-keys` exposes the builder for `request`, with test vectors, so no client assembles it
by hand.

The relay:

1. takes `origin` from its configuration, never from `Host`, so a signature made for one relay
   is worthless at another;
2. verifies the signature with the auth public key of the stored record's current epoch
   (`PUT /v1/account/keys` may instead use the new record's, see below);
3. refuses a `time` more than 60 seconds from its clock with `clock_skew`, whose body adds
   `"server_time": <seconds>` so the client can correct its offset and retry;
4. remembers each `(account, nonce)` for 120 seconds in memory and refuses a repeat with
   `replay`. A restart forgets them; record writes stay safe through their expected version,
   and a replayed read only returns ciphertext.

A failed signature is `unauthorized`, whatever the cause, so the response doesn't say whether
an account exists.

## Account key record

The key record is `srssly-keys`' `AccountKeys` as JSON. The relay stores the bytes exactly as
received and parses them only to verify. It accepts every format version in its configured
range (today: 4).

**Lookup index.** For each record the relay indexes, all in the account's name:

- every passkey's `credential_id_hash` (SHA-256 of the WebAuthn credential ID);
- the recovery slot's lookup ID, when there is a slot:
  `HKDF-SHA256(salt = "srssly/v4/recovery-key", ikm = recovery key's 32 bytes, info = "lookup")`,
  32 bytes, stored in the slot.

An entry owned by another account is refused with `duplicate_lookup`. The index is rebuilt from
the record in the same transaction that stores it.

### `POST /v1/accounts`

Creates an account. It is signed like any request, but with the auth key of the record it
carries, since the relay has no record yet.

```json
{"keys": <AccountKeys>, "attestation": {"kind": "app_attest" | "play_integrity", "token": "<base64url>"}}
```

`attestation` is optional: checked when present, not required. The relay checks that
`AccountKeys::verify_self_signed()` passes (any epoch, so an account can move between relays),
that the account ID is new (`account_exists`), and the registration mode:

| Mode | Sign-up |
| --- | --- |
| `open` | anyone, within the per-IP limit |
| `invite` | needs `"invite": "<token>"` in the body, a single-use token the operator made |
| `closed` | refused with `registration_closed` |

The signature proves the caller holds the record's root. `201` with `{"revision": <u64>}`.

### `GET /v1/passkeys/{credential hash}`, `GET /v1/recovery/{lookup ID}`, unsigned

Usernameless and recovery-key sign-in. `200` with
`{"account": "<id>", "revision": <u64>, "keys": <AccountKeys>}`, or `not_found`. Rate-limited per
IP. Neither path segment is secret, so passkey labels in the record should stay generic.

### `GET /v1/account/keys`

`200` with `{"revision": <u64>, "keys": <AccountKeys>}`.

### `PUT /v1/account/keys`

Replaces the record after adding or removing a passkey, rotating, rebinding or replacing the
recovery key. Header `If-Match: <revision>` names the revision the client started from.

```json
{"keys": <AccountKeys>}
```

The relay accepts it when the new record's `revision` is higher than the stored one and
`verify_successor` against the stored record's `KnownEpoch` passes; otherwise `tampered`,
`stale` or `conflict` (another device wrote first: fetch, redo the change, retry). The request
may be signed with the stored record's auth key or with the new record's. That lets a device
whose rotation was lost by a restored relay push it back, and only a holder of the root can
extend the chain. `200` with `{"revision": <u64>}`.

### `DELETE /v1/account`

Deletes the account, its records and its index entries. `Srssly-Time` must be within 60
seconds. `204`.

## Sync records

### What clients store

A record is `{id, version, body}`. The relay never looks inside `body`.

- **Record names** are the client's own IDs: a `Subscription`'s UUID, or an `ArticleState`'s
  `<subscription UUID>:<hash prefix>`. A subscription's UUID is made from its feed URL (UUIDv5)
  when it is added, and stays the same if `feedURL` changes later. A feed added at a URL whose
  UUID is already taken that way gets a random one.
- **Record IDs** are `HMAC-SHA256(recordIdKey, recordName)`, 32 bytes. `recordIdKey` is 32
  random bytes made when the account is created. It is never rotated, so IDs survive rotation.
- **The keyring** is the record whose ID is 32 zero bytes. Its plaintext holds `recordIdKey` and
  the data keys of earlier epochs that records still use, and it is sealed under the current
  epoch's data key. Rotation writes the new keyring before anything else. Its content is
  `0x01`, `recordIdKey`, then for each earlier epoch in ascending order the epoch (u32) and
  its data key (32 bytes); that fits 111 earlier keys, so clients re-seal old records and drop
  their keys well before then.
- **Envelope**: `0x01` (format), epoch (u32), a 12-byte nonce, then AES-256-GCM ciphertext under
  that epoch's data key. The associated data is the transcript `"srssly/v4/record-body"`,
  account ID, record ID, epoch (u32), so the relay can't move a body to another record or epoch.
  The plaintext is the content's length (u32) then the content then zeros, padded so the
  whole body is the smallest of 256, 1024 or 4096 bytes that fits (at most 4059 bytes of
  content). The relay can still
  replay an older version of one record; clients don't detect that, and the three-way merge
  confines it to that record.
- **Tombstone**: an empty `body`.
- **Undecryptable bodies** (unknown epoch, bad tag) are set aside, never merged, and retried
  after fetching the keyring again.

### Record content

The content inside an envelope is one JSON object (UTF-8) with a `type`. Times are Unix
milliseconds, and their names end in `Ms`. Readers ignore fields they don't know, and leave alone records whose `type` they
don't know.

```json
{"type": "subscription", "id": "<UUID, lower case>", "feedURL": "https://…", "siteURL": "https://…",
 "title": "xkcd", "folder": "Comics", "sortKey": "n", "cacheMode": "automatic",
 "addedAtMs": 1700000000123, "modifiedAtMs": 1700000001500}
{"type": "articleState", "key": "<subscription UUID>:<hash prefix>", "isRead": true,
 "isStarred": false, "modifiedAtMs": 1700000001500}
```

`siteURL` and `folder` are left out when unset. The record name is `id` for a subscription
and `key` for an article state, so a reader can find the local copy of any record it opens.
`modifiedAtMs` breaks ties in the three-way merge: when both sides changed the same field since
the base, the later `modifiedAtMs` wins, and the relay's copy wins an exact tie.

### Versions and sequence

The relay keeps one counter per account. Every record write takes the next value, which is
both the record's `version` and its position in the change feed. Versions never repeat, even
when a tombstone is compacted and its record recreated.

### `POST /v1/records`

```json
{"writes": [{"id": "<32 bytes>", "expected_version": <u64>, "body": "<bytes>"}]}
```

At most 200 writes. `expected_version` is the version the client last saw, or `0` for "doesn't
exist yet". Each write succeeds or fails on its own:

```json
{"results": [
  {"id": "…", "status": "ok", "version": <u64>},
  {"id": "…", "status": "conflict", "version": <u64>, "body": "<bytes>"}
]}
```

On `conflict` the client merges the returned body against its base copy and writes again. A
write whose body equals the stored body returns `ok` with the stored version, so a retry after a
lost response doesn't conflict with itself. A body outside the three sizes, or a write that
would pass the account's quota, fails the whole request (`malformed`, `quota_exceeded`).

### `GET /v1/changes?cursor=<c>&limit=<n>`

Records written after the cursor, oldest first, `limit` at most 500 (the default). With no
cursor, every live record and no tombstones; later pages of that fetch come from its cursor and
can include tombstones, which clients ignore for records they don't have. When `more` is false
the cursor is the account's latest sequence number.

```json
{"changes": [{"id": "…", "version": <u64>, "body": "<bytes>"}], "cursor": "<c>", "more": <bool>}
```

The cursor is opaque to clients. The relay builds it from its store generation (random, made
again whenever the database is restored from a backup) and a sequence number. It answers
`410 reset_required` when the cursor's generation isn't the current one, when its sequence is
beyond the account's counter, or when it is older than the account's compaction floor. The
client then fetches from no cursor and merges everything against its base copies, so nothing
local is lost.

Tombstones are deleted 180 days after they're written, and the compaction floor moves past
them.

Clients call `/changes` on launch, on foreground, after their own writes, and every 60 seconds
while open. There is no push channel in version 1.

## Pairing

A new device shows a QR code holding a mailbox ID and a one-time HPKE public key.

- `POST /v1/pairing`, unsigned, rate-limited per IP: `201` with `{"mailbox": "<16 bytes>"}`.
- `PUT /v1/pairing/{mailbox}`: an existing device drops in `{"sealed": "<bytes>"}`, at most 4 KB:
  the root secret and the sender's `KnownEpoch`, sealed to the QR code's key. `204`. A second PUT gets
  `mailbox_full`, and the scanning device tells its user someone else got there first.
- `GET /v1/pairing/{mailbox}`, unsigned: `200` with `{"sealed": …}` once, then the mailbox is
  gone; `204` while empty; `not_found` once expired. The new device polls every 2 seconds.

The new device then shows the account's passkey labels and a short fingerprint of its record
public key, and joins only when its user confirms. Mailboxes expire after 10 minutes.

## Feed proxy

### `GET /v1/fetch?url=<url>`

Browsers can't read most feeds, because feed sites send no CORS headers, so the web client
fetches feeds and article pages through the relay. Only signed-in accounts may use it; it
counts against the account's request limit. The signature only admits the request: the relay
drops the account before fetching, so the code that sees the URL never sees who asked. The
relay keeps nothing: no cache and no record of what was fetched. Feed sites see the relay's
address, not the reader's.

- `url` must be http or https with no user info, and its host must resolve only to public
  addresses: no loopback, private, link-local, CGNAT or other reserved ranges. The relay
  connects to the addresses it checked, so DNS rebinding can't get past it. Otherwise
  `malformed`.
- `If-None-Match` and `If-Modified-Since` go upstream as sent.
- Up to 5 redirects are followed, each checked the same way.
- The response carries the upstream status (including `304` and error pages, which some sites
  serve with real content), the body, `Content-Type`, `ETag` and `Last-Modified`, plus:
  `Srssly-Upstream-Status`; `Srssly-Final-Url`, the URL after redirects; and
  `Srssly-Permanent-Url` when the first redirects were all permanent (301/308), the URL to
  store as the feed's new address.
- Only `text/*` and XML/JSON types pass, or an untyped body that starts with `<` or `{`, up to
  10 MB after decompression. Anything else, an unreachable site or too many redirects is
  `502 upstream`, which a response without `Srssly-Upstream-Status` distinguishes from an
  upstream 502.
- The body runs under `Content-Security-Policy: sandbox; default-src 'none'` and `nosniff`,
  since it is someone else's page served from the relay's origin.

## Limits

| Limit | Value |
| --- | --- |
| Records per account (tombstones included until compacted) | 50,000 |
| Bytes per account | 64 MB |
| Requests per account | 600 a minute |
| New accounts per IP | 10 a day |
| Unsigned lookups and pairing calls per IP | 60 a minute |

Over a rate limit the relay answers `429 rate_limited` with `Retry-After`. The client IP comes
from `X-Forwarded-For` only when the request arrives from the configured trusted proxy.

Clients keep the record count down: an `ArticleState` for an article that has left its feed and
is older than 90 days is deleted unless it is starred.

## Error codes

| Status | `error` | Meaning |
| --- | --- | --- |
| 400 | `malformed` | Bad JSON, unknown field, bad size or encoding |
| 400 | `unsupported_version` | Key record format outside the relay's range |
| 401 | `unauthorized` | Missing or bad signature, or unknown account |
| 401 | `clock_skew` | `Srssly-Time` too far off; body has `server_time` |
| 401 | `replay` | Nonce already used |
| 403 | `registration_closed` | Sign-up refused by the registration mode or invite |
| 404 | `not_found` | No such passkey, lookup ID or mailbox |
| 409 | `account_exists` | Account ID taken |
| 409 | `duplicate_lookup` | Credential hash or lookup ID belongs to another account |
| 409 | `conflict` | Key record changed since `If-Match` |
| 409 | `tampered` | New key record doesn't descend from the stored one |
| 409 | `stale` | New key record's revision isn't higher |
| 409 | `mailbox_full` | Pairing mailbox already has a payload |
| 410 | `reset_required` | Cursor unusable; fetch from no cursor |
| 413 | `quota_exceeded` | Record or byte quota reached; reads still work |
| 429 | `rate_limited` | Slow down; see `Retry-After` |
| 502 | `upstream` | The feed proxy couldn't fetch the URL or refused its content |
