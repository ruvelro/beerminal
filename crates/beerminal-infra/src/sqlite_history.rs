//! SQLite-backed command history.

use std::fs::{DirBuilder, OpenOptions, Permissions};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use beerminal_core::history::{HistoryEntry, HostKey};
use beerminal_core::ports::{HistoryError, HistoryStore};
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
        command     TEXT NOT NULL,
        cwd         TEXT,
        exit_code   INTEGER,
        started_at  INTEGER NOT NULL,
        duration_ms INTEGER
    );
    CREATE INDEX IF NOT EXISTS history_by_host ON history (user, host, id);
    CREATE TABLE IF NOT EXISTS imported_hosts (
        user TEXT NOT NULL,
        host TEXT NOT NULL,
        PRIMARY KEY (user, host)
    );
";

/// The history database.
pub struct SqliteHistory {
    connection: Connection,
    max_entries_per_host: usize,
    insertions: usize,
}

impl std::fmt::Debug for SqliteHistory {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SqliteHistory")
            .finish_non_exhaustive()
    }
}

impl SqliteHistory {
    /// Opens (creating if needed) the database at `path`, readable only by the user.
    pub fn open(path: &Path, max_entries_per_host: usize) -> Result<Self, HistoryError> {
        if let Some(parent) = path.parent() {
            DirBuilder::new()
                .recursive(true)
                .mode(PRIVATE_DIR)
                .create(parent)
                .map_err(error)?;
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
        Self::with_connection(
            Connection::open_in_memory().map_err(error)?,
            max_entries_per_host,
        )
    }

    fn with_connection(
        connection: Connection,
        max_entries_per_host: usize,
    ) -> Result<Self, HistoryError> {
        connection
            .pragma_update(None, "journal_mode", "WAL")
            .map_err(error)?;
        connection
            .pragma_update(None, "synchronous", "NORMAL")
            .map_err(error)?;
        // Overwrite deleted rows so that removed commands cannot be recovered from the file.
        connection
            .pragma_update(None, "secure_delete", "ON")
            .map_err(error)?;
        connection.execute_batch(SCHEMA).map_err(error)?;
        Ok(Self {
            connection,
            max_entries_per_host,
            insertions: 0,
        })
    }

    fn trim(&self, host: &HostKey) -> Result<(), HistoryError> {
        self.connection
            .execute(
                "DELETE FROM history WHERE user = ?1 AND host = ?2 AND id <= (
                     SELECT id FROM history WHERE user = ?1 AND host = ?2
                     ORDER BY id DESC LIMIT 1 OFFSET ?3)",
                params![
                    host.user,
                    host.host,
                    to_sql_count(self.max_entries_per_host)
                ],
            )
            .map(drop)
            .map_err(error)
    }
}

impl HistoryStore for SqliteHistory {
    fn insert(&mut self, host: &HostKey, entry: &HistoryEntry) -> Result<i64, HistoryError> {
        self.connection
            .execute(
                "INSERT INTO history (user, host, command, cwd, exit_code, started_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    host.user,
                    host.host,
                    entry.command,
                    entry.cwd,
                    entry.exit_code,
                    entry.started_at
                ],
            )
            .map_err(error)?;
        let id = self.connection.last_insert_rowid();
        self.insertions += 1;
        if self.insertions % TRIM_INTERVAL == 0 {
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
                 FROM history WHERE user = ?1 AND host = ?2
                 GROUP BY command ORDER BY latest DESC LIMIT ?3",
            )
            .map_err(error)?;
        let rows = statement
            .query_map(params![host.user, host.host, to_sql_count(limit)], |row| {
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
                "DELETE FROM history WHERE user = ?1 AND host = ?2 AND command = ?3",
                params![host.user, host.host, command],
            )
            .map_err(error)?;
        // Also clear the copy that may linger in the write-ahead log.
        self.connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(error)
    }

    fn was_imported(&self, host: &HostKey) -> Result<bool, HistoryError> {
        self.connection
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM imported_hosts WHERE user = ?1 AND host = ?2)",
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
                    "INSERT INTO history (user, host, command, cwd, exit_code, started_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )
                .map_err(error)?;
            for entry in entries {
                insert
                    .execute(params![
                        host.user,
                        host.host,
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
                "INSERT OR IGNORE INTO imported_hosts (user, host) VALUES (?1, ?2)",
                params![host.user, host.host],
            )
            .map_err(error)?;
        transaction.commit().map_err(error)
    }
}

fn to_sql_count(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn error(source: impl std::fmt::Display) -> HistoryError {
    HistoryError(source.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(name: &str) -> HostKey {
        HostKey {
            user: "ana".to_owned(),
            host: name.to_owned(),
        }
    }

    fn entry(command: &str, started_at: i64) -> HistoryEntry {
        HistoryEntry {
            command: command.to_owned(),
            cwd: Some("/w".to_owned()),
            exit_code: None,
            started_at,
        }
    }

    fn commands(store: &SqliteHistory, host: &HostKey) -> Vec<String> {
        store
            .recent(host, 100)
            .unwrap()
            .into_iter()
            .map(|entry| entry.command)
            .collect()
    }

    #[test]
    fn commands_are_distinct_newest_first_with_latest_data() {
        let mut store = SqliteHistory::in_memory(1000).unwrap();
        let mac = host("mac");
        let first = store.insert(&mac, &entry("make", 10)).unwrap();
        store.insert(&mac, &entry("ls", 20)).unwrap();
        let again = store.insert(&mac, &entry("make", 30)).unwrap();
        store.set_result(first, 1, 5).unwrap();
        store.set_result(again, 0, 7).unwrap();

        let recent = store.recent(&mac, 100).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].command, "make");
        assert_eq!(recent[0].exit_code, Some(0));
        assert_eq!(recent[0].started_at, 30);
        assert_eq!(recent[1].command, "ls");
        assert_eq!(store.recent(&mac, 1).unwrap().len(), 1);
    }

    #[test]
    fn hosts_do_not_share_history() {
        let mut store = SqliteHistory::in_memory(1000).unwrap();
        store.insert(&host("mac"), &entry("local", 1)).unwrap();
        store.insert(&host("server"), &entry("remote", 2)).unwrap();
        let other_user = HostKey {
            user: "root".to_owned(),
            host: "server".to_owned(),
        };
        store.insert(&other_user, &entry("as root", 3)).unwrap();
        assert_eq!(commands(&store, &host("mac")), ["local"]);
        assert_eq!(commands(&store, &host("server")), ["remote"]);
        assert_eq!(commands(&store, &other_user), ["as root"]);
    }

    #[test]
    fn deleting_removes_every_use_on_that_host_only() {
        let mut store = SqliteHistory::in_memory(1000).unwrap();
        let (mac, server) = (host("mac"), host("server"));
        store.insert(&mac, &entry("secret", 1)).unwrap();
        store.insert(&mac, &entry("secret", 2)).unwrap();
        store.insert(&mac, &entry("keep", 3)).unwrap();
        store.insert(&server, &entry("secret", 4)).unwrap();
        store.delete_command(&mac, "secret").unwrap();
        assert_eq!(commands(&store, &mac), ["keep"]);
        assert_eq!(commands(&store, &server), ["secret"]);
    }

    #[test]
    fn import_is_remembered_per_host() {
        let mut store = SqliteHistory::in_memory(1000).unwrap();
        let mac = host("mac");
        assert!(!store.was_imported(&mac).unwrap());
        store
            .import(&mac, &[entry("old", 1), entry("older still", 0)])
            .unwrap();
        assert!(store.was_imported(&mac).unwrap());
        assert!(!store.was_imported(&host("server")).unwrap());
        assert_eq!(commands(&store, &mac), ["older still", "old"]);
    }

    #[test]
    fn old_entries_are_trimmed() {
        let mut store = SqliteHistory::in_memory(50).unwrap();
        let mac = host("mac");
        for index in 0..(TRIM_INTERVAL * 2) {
            store
                .insert(&mac, &entry(&format!("cmd {index}"), index as i64))
                .unwrap();
        }
        let kept = commands(&store, &mac);
        assert_eq!(kept.len(), 50);
        assert_eq!(kept[0], format!("cmd {}", TRIM_INTERVAL * 2 - 1));
    }

    #[test]
    fn the_database_file_is_private_and_persistent() {
        let dir = std::env::temp_dir().join(format!("beerminal-db-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("nested").join("history.db");
        {
            let mut store = SqliteHistory::open(&path, 1000).unwrap();
            store.insert(&host("mac"), &entry("persisted", 1)).unwrap();
        }
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, PRIVATE_FILE);
        let reopened = SqliteHistory::open(&path, 1000).unwrap();
        assert_eq!(commands(&reopened, &host("mac")), ["persisted"]);
        drop(reopened);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
