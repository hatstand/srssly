-- Schema version 1. Opening a database applies whatever it lacks; see
-- store.rs. Account IDs, record IDs and lookups are raw bytes.

-- `generation`: 16 random bytes, made again whenever the database is
-- restored from a backup, so cursors from before the restore are refused.
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value BLOB NOT NULL
) STRICT;

CREATE TABLE accounts (
    account_id BLOB PRIMARY KEY,
    -- The AccountKeys JSON exactly as received.
    keys TEXT NOT NULL,
    revision INTEGER NOT NULL,
    -- The KnownEpoch JSON from verifying `keys`, for checking the next PUT.
    known_epoch TEXT NOT NULL,
    -- The last sequence number written; the next write takes one more.
    sequence INTEGER NOT NULL DEFAULT 0,
    -- Cursors below this are refused: compaction removed tombstones there.
    compaction_floor INTEGER NOT NULL DEFAULT 0,
    record_bytes INTEGER NOT NULL DEFAULT 0,
    created INTEGER NOT NULL
) STRICT;

-- Passkey credential hashes and recovery lookup IDs, rebuilt from the
-- record whenever it is stored.
CREATE TABLE lookups (
    lookup BLOB PRIMARY KEY,
    account_id BLOB NOT NULL REFERENCES accounts ON DELETE CASCADE
) STRICT;
CREATE INDEX lookups_by_account ON lookups (account_id);

CREATE TABLE records (
    account_id BLOB NOT NULL REFERENCES accounts ON DELETE CASCADE,
    record_id BLOB NOT NULL,
    -- The account sequence number of the last write: version and feed
    -- position at once.
    version INTEGER NOT NULL,
    -- Empty for a tombstone.
    body BLOB NOT NULL,
    written INTEGER NOT NULL,
    PRIMARY KEY (account_id, record_id)
) STRICT;
CREATE UNIQUE INDEX records_by_version ON records (account_id, version);

CREATE TABLE pairing (
    mailbox BLOB PRIMARY KEY,
    sealed BLOB,
    expires INTEGER NOT NULL
) STRICT;
