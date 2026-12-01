use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension as _, params};

/// Schema migrations, in order. Opening applies those past the database's
/// `user_version`.
const MIGRATIONS: &[&str] = &[include_str!("schema.sql"), include_str!("schema-2.sql")];

/// The relay's SQLite database: one connection, one writer.
pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> rusqlite::Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let tx = conn.transaction()?;
        let applied: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for migration in MIGRATIONS.iter().skip(applied as usize) {
            tx.execute_batch(migration)?;
        }
        tx.pragma_update(None, "user_version", MIGRATIONS.len() as u32)?;
        let generation: Option<Vec<u8>> = tx
            .query_row("SELECT value FROM meta WHERE key = 'generation'", [], |r| {
                r.get(0)
            })
            .optional()?;
        if generation.is_none() {
            new_generation(&tx)?;
        }
        tx.commit()?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// The connection. Calls block, so async code runs them in
    /// `spawn_blocking`.
    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The store generation, which every cursor carries.
    pub fn generation(&self) -> rusqlite::Result<[u8; 16]> {
        self.conn()
            .query_row("SELECT value FROM meta WHERE key = 'generation'", [], |r| {
                r.get(0)
            })
    }

    /// Makes a new generation, so every outstanding cursor gets
    /// `reset_required`. Run after restoring a backup.
    pub fn new_generation(&self) -> rusqlite::Result<[u8; 16]> {
        new_generation(&self.conn())
    }
}

/// Tombstones are compacted this long after they're written.
pub const TOMBSTONE_TTL: Duration = Duration::from_secs(180 * 86_400);

impl Store {
    /// Deletes expired pairing mailboxes and compacts old tombstones,
    /// moving each account's compaction floor past them so cursors that
    /// could have missed one get `reset_required`.
    pub fn sweep(&self, now: u64) -> rusqlite::Result<()> {
        let cutoff = now.saturating_sub(TOMBSTONE_TTL.as_secs()) as i64;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM pairing WHERE expires <= ?1", [now as i64])?;
        tx.execute(
            "UPDATE accounts SET compaction_floor = max(compaction_floor, old.version)
             FROM (SELECT account_id, max(version) AS version FROM records
                   WHERE length(body) = 0 AND written < ?1 GROUP BY account_id) AS old
             WHERE accounts.account_id = old.account_id",
            [cutoff],
        )?;
        tx.execute(
            "DELETE FROM records WHERE length(body) = 0 AND written < ?1",
            [cutoff],
        )?;
        tx.commit()
    }
}

impl Store {
    /// Makes a single-use invite token for `SRSSLY_REGISTRATION=invite`
    /// and returns it, base64url. Only its hash is stored.
    pub fn new_invite(&self, now: u64) -> rusqlite::Result<String> {
        use base64::Engine as _;
        let token: [u8; 16] = crate::random_bytes();
        self.conn().execute(
            "INSERT INTO invites (token_hash, created) VALUES (?1, ?2)",
            params![invite_hash(&token), now as i64],
        )?;
        Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(token))
    }
}

pub fn invite_hash(token: &[u8]) -> [u8; 32] {
    use sha2::Digest as _;
    sha2::Sha256::digest(token).into()
}

fn new_generation(conn: &Connection) -> rusqlite::Result<[u8; 16]> {
    let generation: [u8; 16] = crate::random_bytes();
    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES ('generation', ?1)",
        params![generation],
    )?;
    Ok(generation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_keeps_schema_and_generation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("relay.db");
        let first = Store::open(&path).unwrap().generation().unwrap();
        let store = Store::open(&path).unwrap();
        assert_eq!(store.generation().unwrap(), first);
        let conn = store.conn();
        let version: u32 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version as usize, MIGRATIONS.len());
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn upgrades_a_version_1_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("relay.db");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.pragma_update(None, "user_version", 1).unwrap();
        drop(old);
        let store = Store::open(&path).unwrap();
        let token = store.new_invite(0).unwrap();
        assert_eq!(token.len(), 22);
    }

    #[test]
    fn a_new_generation_replaces_the_old() {
        let store = Store::open_in_memory().unwrap();
        let old = store.generation().unwrap();
        let new = store.new_generation().unwrap();
        assert_ne!(old, new);
        assert_eq!(store.generation().unwrap(), new);
    }

    #[test]
    fn sweeping_compacts_old_tombstones_and_mailboxes() {
        let store = Store::open_in_memory().unwrap();
        let now = 1_000 + TOMBSTONE_TTL.as_secs();
        store
            .conn()
            .execute_batch(
                "INSERT INTO accounts (account_id, keys, revision, known_epoch, created, sequence)
                     VALUES (x'01', '{}', 1, '{}', 0, 4);
                 INSERT INTO records VALUES
                     (x'01', x'a1', 1, x'', 999),
                     (x'01', x'a2', 2, x'00', 0),
                     (x'01', x'a3', 3, x'', 999),
                     (x'01', x'a4', 4, x'', 1000);
                 INSERT INTO pairing VALUES (x'b1', NULL, 1000), (x'b2', NULL, 2000000000);",
            )
            .unwrap();
        store.sweep(now).unwrap();
        let conn = store.conn();
        let left: Vec<i64> = conn
            .prepare("SELECT version FROM records ORDER BY version")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(left, [2, 4], "live records and young tombstones stay");
        let floor: i64 = conn
            .query_row("SELECT compaction_floor FROM accounts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(floor, 3);
        let mailboxes: i64 = conn
            .query_row("SELECT count(*) FROM pairing", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mailboxes, 1);
    }

    #[test]
    fn deleting_an_account_deletes_its_rows() {
        let store = Store::open_in_memory().unwrap();
        let conn = store.conn();
        conn.execute_batch(
            "INSERT INTO accounts (account_id, keys, revision, known_epoch, created)
                 VALUES (x'01', '{}', 1, '{}', 0);
             INSERT INTO lookups VALUES (x'aa', x'01');
             INSERT INTO records VALUES (x'01', x'bb', 1, x'', 0);
             DELETE FROM accounts;",
        )
        .unwrap();
        let rows: i64 = conn
            .query_row(
                "SELECT (SELECT count(*) FROM lookups) + (SELECT count(*) FROM records)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 0);
    }
}
