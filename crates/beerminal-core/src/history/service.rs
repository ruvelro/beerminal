//! Keeps the stored history and its in-memory view in step with the shell.

use super::entry::{HistoryEntry, HostKey};
use super::list::HistoryList;
use super::policy::command_to_store;
use crate::block::Block;
use crate::ports::{HistoryError, HistoryStore};

/// How many distinct commands are kept in memory for browsing.
const LOADED_ENTRIES: usize = 5_000;

/// The history of the host the shell is currently on.
pub struct HistoryService {
    store: Box<dyn HistoryStore>,
    redact_secrets: bool,
    host: Option<HostKey>,
    list: HistoryList,
    /// Block id and storage id of the command currently running.
    running: Option<(u64, i64)>,
    /// Hosts whose import is settled for this session: asking the store
    /// again after every command would only make the prompt wait for it.
    settled_imports: Vec<HostKey>,
}

impl std::fmt::Debug for HistoryService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("HistoryService").field("host", &self.host).finish_non_exhaustive()
    }
}

impl HistoryService {
    #[must_use]
    pub fn new(store: Box<dyn HistoryStore>, redact_secrets: bool) -> Self {
        Self {
            store,
            redact_secrets,
            host: None,
            list: HistoryList::default(),
            running: None,
            settled_imports: Vec::new(),
        }
    }

    pub fn set_redaction(&mut self, redact_secrets: bool) {
        self.redact_secrets = redact_secrets;
    }

    #[must_use]
    pub fn redacts(&self) -> bool {
        self.redact_secrets
    }

    /// The commands of the current host, newest first.
    #[must_use]
    pub fn list(&self) -> &HistoryList {
        &self.list
    }

    /// Whether `host`'s shell history still has to be imported.
    pub fn needs_import(&mut self, host: &HostKey) -> Result<bool, HistoryError> {
        if self.settled_imports.contains(host) {
            return Ok(false);
        }
        let imported = self.store.was_imported(host)?;
        if imported {
            self.settled_imports.push(host.clone());
        }
        Ok(!imported)
    }

    /// Gives up on importing `host`'s history until the next launch: its
    /// file could not be read now, and nothing is recorded as imported.
    pub fn skip_import(&mut self, host: &HostKey) {
        if !self.settled_imports.contains(host) {
            self.settled_imports.push(host.clone());
        }
    }

    /// Imports `entries` (oldest first) as the starting history of `host`.
    pub fn import(&mut self, host: &HostKey, entries: &[HistoryEntry]) -> Result<(), HistoryError> {
        self.store.import(host, entries)?;
        self.skip_import(host);
        // Force a reload so the imported commands show up.
        if self.host.as_ref() == Some(host) {
            self.host = None;
        }
        Ok(())
    }

    /// Switches to the history of `host`, loading it if it is not the current one.
    pub fn enter_host(&mut self, host: &HostKey) -> Result<(), HistoryError> {
        if self.host.as_ref() == Some(host) {
            return Ok(());
        }
        self.list = HistoryList::new(self.store.recent(host, LOADED_ENTRIES)?);
        self.host = Some(host.clone());
        Ok(())
    }

    /// Records that the shell started running `block`'s command at `now`
    /// (seconds since the Unix epoch).
    pub fn command_started(&mut self, block: &Block, now: i64) -> Result<(), HistoryError> {
        self.running = None;
        let Some(host) = HostKey::from_context(&block.context) else {
            return Ok(());
        };
        let Some(command) = command_to_store(&block.command, self.redact_secrets) else {
            return Ok(());
        };
        let entry = HistoryEntry {
            command,
            cwd: block.context.cwd.clone(),
            exit_code: None,
            started_at: now,
        };
        let id = self.store.insert(&host, &entry)?;
        self.running = Some((block.id, id));
        if self.host.as_ref() == Some(&host) {
            self.list.record(entry);
        }
        Ok(())
    }

    /// Records how `block`'s command ended.
    pub fn command_finished(&mut self, block: &Block) -> Result<(), HistoryError> {
        let Some((_, id)) = self.running.take_if(|(block_id, _)| *block_id == block.id) else {
            return Ok(());
        };
        let Some(exit_code) = block.exit_code else {
            return Ok(());
        };
        if let Some(command) = command_to_store(&block.command, self.redact_secrets) {
            self.list.set_exit_code(&command, exit_code);
        }
        let millis = block.duration.map_or(0, |duration| duration.as_millis());
        self.store.set_result(id, exit_code, i64::try_from(millis).unwrap_or(i64::MAX))
    }

    /// Permanently deletes `command` from the current host's history.
    pub fn remove(&mut self, command: &str) -> Result<(), HistoryError> {
        self.list.remove(command);
        match &self.host {
            Some(host) => self.store.delete_command(host, command),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::ShellContext;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    /// What the fake store was asked to do.
    #[derive(Default)]
    struct Log {
        inserted: Vec<(HostKey, HistoryEntry)>,
        results: Vec<(i64, i32, i64)>,
        deleted: Vec<String>,
        imported: Vec<HostKey>,
    }

    struct FakeStore(Rc<RefCell<Log>>);

    impl HistoryStore for FakeStore {
        fn insert(&mut self, host: &HostKey, entry: &HistoryEntry) -> Result<i64, HistoryError> {
            let mut log = self.0.borrow_mut();
            log.inserted.push((host.clone(), entry.clone()));
            Ok(log.inserted.len() as i64)
        }

        fn set_result(
            &mut self,
            id: i64,
            exit_code: i32,
            duration_ms: i64,
        ) -> Result<(), HistoryError> {
            self.0.borrow_mut().results.push((id, exit_code, duration_ms));
            Ok(())
        }

        fn recent(&self, host: &HostKey, _limit: usize) -> Result<Vec<HistoryEntry>, HistoryError> {
            let log = self.0.borrow();
            Ok(log
                .inserted
                .iter()
                .rev()
                .filter(|(h, _)| h == host)
                .map(|(_, e)| e.clone())
                .collect())
        }

        fn delete_command(&mut self, _host: &HostKey, command: &str) -> Result<(), HistoryError> {
            self.0.borrow_mut().deleted.push(command.to_owned());
            Ok(())
        }

        fn was_imported(&self, host: &HostKey) -> Result<bool, HistoryError> {
            Ok(self.0.borrow().imported.contains(host))
        }

        fn import(&mut self, host: &HostKey, entries: &[HistoryEntry]) -> Result<(), HistoryError> {
            let mut log = self.0.borrow_mut();
            log.imported.push(host.clone());
            log.inserted.extend(entries.iter().map(|entry| (host.clone(), entry.clone())));
            Ok(())
        }
    }

    fn host(name: &str) -> HostKey {
        HostKey { user: "ana".to_owned(), host: name.to_owned(), remote: false }
    }

    fn block(id: u64, command: &str, host_name: &str, exit_code: Option<i32>) -> Block {
        Block {
            id,
            command: command.to_owned(),
            context: ShellContext {
                cwd: Some("/work".to_owned()),
                user: Some("ana".to_owned()),
                host: Some(host_name.to_owned()),
                ..ShellContext::default()
            },
            extent: None,
            exit_code,
            started_at: Duration::ZERO,
            duration: Some(Duration::from_millis(1500)),
        }
    }

    fn service() -> (HistoryService, Rc<RefCell<Log>>) {
        let log = Rc::new(RefCell::new(Log::default()));
        (HistoryService::new(Box::new(FakeStore(Rc::clone(&log))), true), log)
    }

    #[test]
    fn a_command_is_stored_when_it_starts_and_completed_when_it_ends() {
        let (mut service, log) = service();
        service.enter_host(&host("mac")).unwrap();
        service.command_started(&block(1, "make", "mac", None), 100).unwrap();
        assert_eq!(service.list().entries()[0].command, "make");
        assert_eq!(log.borrow().inserted[0].1.cwd.as_deref(), Some("/work"));

        service.command_finished(&block(1, "make", "mac", Some(2))).unwrap();
        assert_eq!(log.borrow().results, [(1, 2, 1500)]);
        assert_eq!(service.list().entries()[0].exit_code, Some(2));
    }

    #[test]
    fn secrets_are_redacted_and_space_prefixed_commands_skipped() {
        let (mut service, log) = service();
        service.enter_host(&host("mac")).unwrap();
        service.command_started(&block(1, "export API_TOKEN=abc", "mac", None), 1).unwrap();
        service.command_started(&block(2, " secret thing", "mac", None), 2).unwrap();
        service.command_finished(&block(2, " secret thing", "mac", Some(0))).unwrap();
        let log = log.borrow();
        assert_eq!(log.inserted.len(), 1);
        assert_eq!(log.inserted[0].1.command, "export API_TOKEN=[REDACTED]");
        assert!(log.results.is_empty());
    }

    #[test]
    fn each_host_has_its_own_history() {
        let (mut service, _log) = service();
        service.enter_host(&host("mac")).unwrap();
        service.command_started(&block(1, "local", "mac", None), 1).unwrap();
        service.command_started(&block(2, "remote", "server", None), 2).unwrap();
        assert_eq!(service.list().entries().len(), 1, "a remote command is not shown locally");

        service.enter_host(&host("server")).unwrap();
        assert_eq!(service.list().entries()[0].command, "remote");
        assert_eq!(service.list().entries().len(), 1);
    }

    #[test]
    fn removal_reaches_the_store() {
        let (mut service, log) = service();
        service.enter_host(&host("mac")).unwrap();
        service.command_started(&block(1, "oops", "mac", None), 1).unwrap();
        service.remove("oops").unwrap();
        assert!(service.list().entries().is_empty());
        assert_eq!(log.borrow().deleted, ["oops"]);
    }

    #[test]
    fn import_happens_once_and_is_visible() {
        let (mut service, _log) = service();
        let mac = host("mac");
        service.enter_host(&mac).unwrap();
        assert!(service.needs_import(&mac).unwrap());
        service.import(&mac, &[HistoryEntry::new("old one")]).unwrap();
        service.enter_host(&mac).unwrap();
        assert!(!service.needs_import(&mac).unwrap());
        assert_eq!(service.list().entries()[0].command, "old one");
    }

    #[test]
    fn a_skipped_import_is_not_asked_again_nor_recorded() {
        let (mut service, log) = service();
        let mac = host("mac");
        assert!(service.needs_import(&mac).unwrap());
        service.skip_import(&mac);
        assert!(!service.needs_import(&mac).unwrap());
        assert!(log.borrow().imported.is_empty(), "the next launch tries again");
    }

    #[test]
    fn results_of_unknown_blocks_are_ignored() {
        let (mut service, log) = service();
        service.command_finished(&block(9, "x", "mac", Some(0))).unwrap();
        assert!(log.borrow().results.is_empty());
    }
}
