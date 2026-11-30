//! Port for the persistent command history.

use crate::history::{HistoryEntry, HostKey};

#[derive(Debug, thiserror::Error)]
#[error("history storage failed: {0}")]
pub struct HistoryError(pub String);

/// Durable storage of the history, kept separately for every host.
pub trait HistoryStore {
    /// Stores a command that just started. Returns an id to report its result with.
    fn insert(&mut self, host: &HostKey, entry: &HistoryEntry) -> Result<i64, HistoryError>;

    /// Records how the command stored as `id` ended.
    fn set_result(&mut self, id: i64, exit_code: i32, duration_ms: i64)
        -> Result<(), HistoryError>;

    /// The most recent distinct commands of `host`, newest first.
    fn recent(&self, host: &HostKey, limit: usize) -> Result<Vec<HistoryEntry>, HistoryError>;

    /// Permanently deletes every use of `command` on `host`.
    fn delete_command(&mut self, host: &HostKey, command: &str) -> Result<(), HistoryError>;

    /// Whether the shell's own history was already imported for `host`.
    fn was_imported(&self, host: &HostKey) -> Result<bool, HistoryError>;

    /// Stores commands imported from elsewhere (oldest first) and remembers
    /// that `host` has been imported.
    fn import(&mut self, host: &HostKey, entries: &[HistoryEntry]) -> Result<(), HistoryError>;
}

/// A store that remembers nothing, for when no real storage is available.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoHistory;

impl HistoryStore for NoHistory {
    fn insert(&mut self, _host: &HostKey, _entry: &HistoryEntry) -> Result<i64, HistoryError> {
        Ok(0)
    }

    fn set_result(
        &mut self,
        _id: i64,
        _exit_code: i32,
        _duration_ms: i64,
    ) -> Result<(), HistoryError> {
        Ok(())
    }

    fn recent(&self, _host: &HostKey, _limit: usize) -> Result<Vec<HistoryEntry>, HistoryError> {
        Ok(Vec::new())
    }

    fn delete_command(&mut self, _host: &HostKey, _command: &str) -> Result<(), HistoryError> {
        Ok(())
    }

    fn was_imported(&self, _host: &HostKey) -> Result<bool, HistoryError> {
        // Claiming it was imported avoids reading files for nothing.
        Ok(true)
    }

    fn import(&mut self, _host: &HostKey, _entries: &[HistoryEntry]) -> Result<(), HistoryError> {
        Ok(())
    }
}
