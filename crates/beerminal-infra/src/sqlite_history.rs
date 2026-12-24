//! SQLite-backed command history.

use std::fs::{DirBuilder, OpenOptions, Permissions};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use beerminal_core::history::{HistoryEntry, HostKey};
use beerminal_core::ports::{HistoryError, HistoryStore, RemoteHostStore};
use rusqlite::{params, Connection};

const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
/// Old entries are trimmed once every this many insertions.
const TRIM_INTERVAL: usize = 200;

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS history (
        id          INTEGER PRIMARY KEY,
        user        TEXT NOT NULL,
        host        TEXT NOT NULL,
        remote      INTEGER NOT NULL DEFAULT 0,
        command     TEXT NOT NULL,
        cwd         TEXT,
        exit_code   INTEGER,
        started_at  INTEGER NOT NULL,
        duration_ms INTEGER
    );
    CREATE TABLE IF NOT EXISTS imported_hosts (
        user TEXT NOT NULL,
        host TEXT NOT NULL,
        PRIMARY KEY (user, host)
    );
    CREATE TABLE IF NOT EXISTS imported_remote_hosts (
        user TEXT NOT NULL,
        host TEXT NOT NULL,
        PRIMARY KEY (user, host)
    );
    CREATE TABLE IF NOT EXISTS remote_hosts (
        destination TEXT PRIMARY KEY,
        integrate   INTEGER NOT NULL
    );
";

/// Applied after [`SCHEMA`], once every column it mentions is known to exist.
const INDEXES: &str = "
    DROP INDEX IF EXISTS history_by_host;
    CREATE INDEX IF NOT EXISTS history_by_origin ON history (user, host, remote, id);
";

/// The history database.
pub struct SqliteHistory {
    connection: Connection,
    max_entries_per_host: usize,
    insertions: usize,
}

impl std::fmt::Debug for SqliteHistory {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("SqliteHistory").finish_non_exhaustive()
    }
}

impl SqliteHistory {
    /// Opens (creating if needed) the database at `path`, readable only by the user.
    pub fn open(path: &Path, max_entries_per_host: usize) -> Result<Self, HistoryError> {
        if let Some(parent) = path.parent() {
            DirBuilder::new().recursive(true).mode(PRIVATE_DIR).create(parent).map_err(error)?;
        }
        // Create the file ourselves so it never exists with wider permissions.
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(PRIVATE_FILE)
            .open(path)
            .map_err(error)?;
        std::fs::set_permissions(path, Permissions::from_mode(PRIVATE_FILE)).map_err(error)?;
        Self::with_connection(Connection::open(path).map_err(error)?, max_entries_per_host)
    }

    /// A database that lives only in memory.
    pub fn in_memory(max_entries_per_host: usize) -> Result<Self, HistoryError> {
        Self::with_connection(Connection::open_in_memory().map_err(error)?, max_entries_per_host)
    }

    fn with_connection(
        connection: Connection,
        max_entries_per_host: usize,
    ) -> Result<Self, HistoryError> {
        connection.pragma_update(None, "journal_mode", "WAL").map_err(error)?;
        connection.pragma_update(None, "synchronous", "NORMAL").map_err(error)?;
        // Overwrite deleted rows so that removed commands cannot be recovered from the file.
        connection.pragma_update(None, "secure_delete", "ON").map_err(error)?;
        connection.execute_batch(SCHEMA).map_err(error)?;
        migrate(&connection)?;
        connection.execute_batch(INDEXES).map_err(error)?;
        Ok(Self { connection, max_entries_per_host, insertions: 0 })
    }

    fn trim(&self, host: &HostKey) -> Result<(), HistoryError> {
        self.connection
            .execute(
                "DELETE FROM history WHERE user = ?1 AND host = ?2 AND remote = ?3 AND id <= (
                     SELECT id FROM history WHERE user = ?1 AND host = ?2 AND remote = ?3
                     ORDER BY id DESC LIMIT 1 OFFSET ?4)",
                params![host.user, host.host, host.remote, to_sql_count(self.max_entries_per_host)],
            )
            .map(drop)
            .map_err(error)
    }
}

impl HistoryStore for SqliteHistory {
    fn insert(&mut self, host: &HostKey, entry: &HistoryEntry) -> Result<i64, HistoryError> {
        self.connection
            .execute(
                "INSERT INTO history (user, host, remote, command, cwd, exit_code, started_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    host.user,
                    host.host,
                    host.remote,
                    entry.command,
                    entry.cwd,
                    entry.exit_code,
                    entry.started_at
                ],
            )
            .map_err(error)?;
        let id = self.connection.last_insert_rowid();
        self.insertions += 1;
        // On the first insertion too: the count starts again with every
        // connection (one per tab and launch), and few of them reach the
        // interval, so waiting for it would leave the limit unenforced.
        if self.insertions % TRIM_INTERVAL == 1 {
            self.trim(host)?;
        }
        Ok(id)
    }

    fn set_result(
        &mut self,
        id: i64,
        exit_code: i32,
        duration_ms: i64,
    ) -> Result<(), HistoryError> {
        self.connection
            .execute(
                "UPDATE history SET exit_code = ?2, duration_ms = ?3 WHERE id = ?1",
                params![id, exit_code, duration_ms],
            )
            .map(drop)
            .map_err(error)
    }

    fn recent(&self, host: &HostKey, limit: usize) -> Result<Vec<HistoryEntry>, HistoryError> {
        // With MAX(id), SQLite takes the other columns from that same row:
        // each command appears once, with the data of its latest use.
        let mut statement = self
            .connection
            .prepare(
                "SELECT command, cwd, exit_code, started_at, MAX(id) AS latest
                 FROM history WHERE user = ?1 AND host = ?2 AND remote = ?3
                 GROUP BY command ORDER BY latest DESC LIMIT ?4",
            )
            .map_err(error)?;
        let rows = statement
            .query_map(params![host.user, host.host, host.remote, to_sql_count(limit)], |row| {
                Ok(HistoryEntry {
                    command: row.get(0)?,
                    cwd: row.get(1)?,
                    exit_code: row.get(2)?,
                    started_at: row.get(3)?,
                })
            })
            .map_err(error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(error)
    }

    fn delete_command(&mut self, host: &HostKey, command: &str) -> Result<(), HistoryError> {
        self.connection
            .execute(
                "DELETE FROM history
                 WHERE user = ?1 AND host = ?2 AND remote = ?3 AND command = ?4",
                params![host.user, host.host, host.remote, command],
            )
            .map_err(error)?;
        // Also clear the copy that may linger in the write-ahead log.
        self.connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").map_err(error)
    }

    fn was_imported(&self, host: &HostKey) -> Result<bool, HistoryError> {
        self.connection
            .query_row(
                &format!(
                    "SELECT EXISTS (SELECT 1 FROM {} WHERE user = ?1 AND host = ?2)",
                    imports_table(host)
                ),
                params![host.user, host.host],
                |row| row.get(0),
            )
            .map_err(error)
    }

    fn import(&mut self, host: &HostKey, entries: &[HistoryEntry]) -> Result<(), HistoryError> {
        let transaction = self.connection.transaction().map_err(error)?;
        {
            let mut insert = transaction
                .prepare(
                    "INSERT INTO history (user, host, remote, command, cwd, exit_code, started_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .map_err(error)?;
            for entry in entries {
                insert
                    .execute(params![
                        host.user,
                        host.host,
                        host.remote,
                        entry.command,
                        entry.cwd,
                        entry.exit_code,
                        entry.started_at
                    ])
                    .map_err(error)?;
            }
        }
        transaction
            .execute(
                &format!(
                    "INSERT OR IGNORE INTO {} (user, host) VALUES (?1, ?2)",
                    imports_table(host)
                ),
                params![host.user, host.host],
            )
            .map_err(error)?;
        transaction.commit().map_err(error)
    }
}

impl RemoteHostStore for SqliteHistory {
    fn decision(&self, destination: &str) -> Option<bool> {
        self.connection
            .query_row(
                "SELECT integrate FROM remote_hosts WHERE destination = ?1",
                params![destination],
                |row| row.get(0),
            )
            .ok()
    }

    fn remember(&mut self, destination: &str, integrate: bool) {
        // Not being able to remember only means the question is asked again.
        let _ = self.connection.execute(
            "INSERT INTO remote_hosts (destination, integrate) VALUES (?1, ?2)
             ON CONFLICT (destination) DO UPDATE SET integrate = excluded.integrate",
            params![destination, integrate],
        );
    }
}

/// The version of the database this program writes, kept in SQLite's
/// `user_version`.
///
/// 1. Remote shells are known by the destination the user typed, not by the
///    name they give themselves.
const VERSION: i64 = 1;

/// Brings a database created by an earlier version up to date.
fn migrate(connection: &Connection) -> Result<(), HistoryError> {
    let version: i64 =
        connection.query_row("PRAGMA user_version", [], |row| row.get(0)).map_err(error)?;
    if version >= VERSION {
        return Ok(());
    }
    add_remote_column(connection)?;
    // What remote shells stored under the names they claimed cannot be told
    // apart from what an impostor could have stored: it is dropped, and each
    // server's own history is imported again the next time it is entered.
    connection
        .execute_batch(&format!(
            "BEGIN;
             DELETE FROM history WHERE remote = 1;
             DELETE FROM imported_remote_hosts;
             PRAGMA user_version = {VERSION};
             COMMIT;"
        ))
        .map_err(error)
}

/// Databases older than remote shells have no column to tell them apart.
fn add_remote_column(connection: &Connection) -> Result<(), HistoryError> {
    let has_remote: bool = connection
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info('history') WHERE name = 'remote')",
            [],
            |row| row.get(0),
        )
        .map_err(error)?;
    if !has_remote {
        // Everything stored before remote shells existed was local.
        connection
            .execute_batch("ALTER TABLE history ADD COLUMN remote INTEGER NOT NULL DEFAULT 0;")
            .map_err(error)?;
    }
    Ok(())
}

/// Where it is noted that a shell's own history was imported. A remote
/// shell names itself, so it never shares the mark of a local one.
fn imports_table(host: &HostKey) -> &'static str {
    if host.remote {
        "imported_remote_hosts"
    } else {
        "imported_hosts"
    }
}

fn to_sql_count(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn error(source: impl std::fmt::Display) -> HistoryError {
    HistoryError(source.to_string())
}

#[cfg(test)]
#[path = "sqlite_history_tests.rs"]
mod tests;
