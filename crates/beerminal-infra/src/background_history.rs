//! Writing the history without making the caller wait for the disk.
//!
//! Every command the user runs is stored when it starts and completed when
//! it ends, and both happen on the thread that draws the window. Here the
//! writes are queued for a worker thread; only the rare questions (loading a
//! host's history, whether it was imported) wait for an answer, and they are
//! answered after everything queued before them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use beerminal_core::history::{HistoryEntry, HostKey};
use beerminal_core::ports::{HistoryError, HistoryStore};

/// Results are awaited for the newest commands only; older tickets are dropped.
const MAX_OPEN_TICKETS: usize = 256;

type Reply<T> = Sender<Result<T, HistoryError>>;

enum Task {
    Insert { ticket: i64, host: HostKey, entry: HistoryEntry },
    SetResult { ticket: i64, exit_code: i32, duration_ms: i64 },
    Delete { host: HostKey, command: String },
    Import { host: HostKey, entries: Vec<HistoryEntry> },
    Recent { host: HostKey, limit: usize, reply: Reply<Vec<HistoryEntry>> },
    WasImported { host: HostKey, reply: Reply<bool> },
}

/// A history store whose writes happen on a thread of their own. Copies
/// share that thread and its store: every tab writes through the same one.
#[derive(Clone)]
pub struct BackgroundHistory {
    shared: Arc<Shared>,
}

/// What the copies have in common; the worker ends with the last of them.
struct Shared {
    /// `None` only while being dropped.
    tasks: Option<Sender<Task>>,
    worker: Option<JoinHandle<()>>,
    /// A write that failed and has not been reported yet.
    failure: Arc<Mutex<Option<HistoryError>>>,
    next_ticket: AtomicI64,
}

impl std::fmt::Debug for BackgroundHistory {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("BackgroundHistory").finish_non_exhaustive()
    }
}

impl BackgroundHistory {
    /// Moves `store` to a new thread. Fails only if the thread cannot start.
    pub fn start<S: HistoryStore + Send + 'static>(store: S) -> std::io::Result<Self> {
        let (tasks, queue) = channel();
        let failure = Arc::new(Mutex::new(None));
        let failures = Arc::clone(&failure);
        let worker = std::thread::Builder::new()
            .name("history".to_owned())
            .spawn(move || work(store, &queue, &failures))?;
        let next_ticket = AtomicI64::new(1);
        let shared = Shared { tasks: Some(tasks), worker: Some(worker), failure, next_ticket };
        Ok(Self { shared: Arc::new(shared) })
    }

    /// Queues a write and reports the last one that failed, if any.
    fn write(&self, task: Task) -> Result<(), HistoryError> {
        self.send(task)?;
        match self.shared.failure.lock().ok().and_then(|mut failure| failure.take()) {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn send(&self, task: Task) -> Result<(), HistoryError> {
        let Some(tasks) = &self.shared.tasks else {
            return Err(stopped());
        };
        tasks.send(task).map_err(|_| stopped())
    }

    /// Asks the worker something and waits for the answer.
    fn ask<T>(&self, task: impl FnOnce(Reply<T>) -> Task) -> Result<T, HistoryError> {
        let (reply, answer) = channel();
        self.send(task(reply))?;
        answer.recv().map_err(|_| stopped())?
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // Closing the queue lets the worker finish what is left; waiting for
        // it keeps the last command from being lost when the program ends.
        self.tasks = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl HistoryStore for BackgroundHistory {
    fn insert(&mut self, host: &HostKey, entry: &HistoryEntry) -> Result<i64, HistoryError> {
        let ticket = self.shared.next_ticket.fetch_add(1, Ordering::Relaxed);
        self.write(Task::Insert { ticket, host: host.clone(), entry: entry.clone() })?;
        Ok(ticket)
    }

    fn set_result(
        &mut self,
        id: i64,
        exit_code: i32,
        duration_ms: i64,
    ) -> Result<(), HistoryError> {
        self.write(Task::SetResult { ticket: id, exit_code, duration_ms })
    }

    fn recent(&self, host: &HostKey, limit: usize) -> Result<Vec<HistoryEntry>, HistoryError> {
        self.ask(|reply| Task::Recent { host: host.clone(), limit, reply })
    }

    fn delete_command(&mut self, host: &HostKey, command: &str) -> Result<(), HistoryError> {
        self.write(Task::Delete { host: host.clone(), command: command.to_owned() })
    }

    fn was_imported(&self, host: &HostKey) -> Result<bool, HistoryError> {
        self.ask(|reply| Task::WasImported { host: host.clone(), reply })
    }

    fn import(&mut self, host: &HostKey, entries: &[HistoryEntry]) -> Result<(), HistoryError> {
        self.write(Task::Import { host: host.clone(), entries: entries.to_vec() })
    }
}

/// Runs the queued tasks in order until the queue is closed.
fn work<S: HistoryStore>(
    mut store: S,
    queue: &Receiver<Task>,
    failures: &Mutex<Option<HistoryError>>,
) {
    // The id the store gave to each command whose result is still awaited.
    let mut stored: HashMap<i64, i64> = HashMap::new();
    for task in queue {
        let written = match task {
            Task::Insert { ticket, host, entry } => store.insert(&host, &entry).map(|id| {
                if stored.len() >= MAX_OPEN_TICKETS {
                    stored.clear();
                }
                stored.insert(ticket, id);
            }),
            Task::SetResult { ticket, exit_code, duration_ms } => match stored.remove(&ticket) {
                Some(id) => store.set_result(id, exit_code, duration_ms),
                None => Ok(()),
            },
            Task::Delete { host, command } => store.delete_command(&host, &command),
            Task::Import { host, entries } => store.import(&host, &entries),
            Task::Recent { host, limit, reply } => {
                let _ = reply.send(store.recent(&host, limit));
                Ok(())
            }
            Task::WasImported { host, reply } => {
                let _ = reply.send(store.was_imported(&host));
                Ok(())
            }
        };
        if let (Err(error), Ok(mut failure)) = (written, failures.lock()) {
            *failure = Some(error);
        }
    }
}

fn stopped() -> HistoryError {
    HistoryError("the history worker has stopped".to_owned())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::SqliteHistory;
    use beerminal_core::ports::NoHistory;

    fn host() -> HostKey {
        HostKey { user: "ruvelro".to_owned(), host: "mac".to_owned(), remote: false }
    }

    fn entry(command: &str, started_at: i64) -> HistoryEntry {
        HistoryEntry { command: command.to_owned(), cwd: None, exit_code: None, started_at }
    }

    #[test]
    fn copies_share_one_store_and_their_results_do_not_mix() {
        let mut one = BackgroundHistory::start(SqliteHistory::in_memory(100).unwrap()).unwrap();
        let mut other = one.clone();
        let first = one.insert(&host(), &entry("make", 1)).unwrap();
        let second = other.insert(&host(), &entry("ls", 2)).unwrap();
        assert_ne!(first, second);
        other.set_result(second, 3, 10).unwrap();
        one.set_result(first, 0, 10).unwrap();
        drop(other);
        let recent = one.recent(&host(), 10).unwrap();
        let seen: Vec<(&str, Option<i32>)> =
            recent.iter().map(|entry| (entry.command.as_str(), entry.exit_code)).collect();
        assert_eq!(seen, [("ls", Some(3)), ("make", Some(0))]);
    }

    #[test]
    fn writes_are_done_in_order_before_any_question_is_answered() {
        let mut history = BackgroundHistory::start(SqliteHistory::in_memory(100).unwrap()).unwrap();
        assert!(!history.was_imported(&host()).unwrap());
        let first = history.insert(&host(), &entry("make", 1)).unwrap();
        let second = history.insert(&host(), &entry("make test", 2)).unwrap();
        history.set_result(second, 2, 150).unwrap();
        history.set_result(first, 0, 90).unwrap();
        history.import(&host(), &[entry("ls", 0)]).unwrap();
        history.delete_command(&host(), "ls").unwrap();

        let recent = history.recent(&host(), 10).unwrap();
        let seen: Vec<(&str, Option<i32>)> =
            recent.iter().map(|entry| (entry.command.as_str(), entry.exit_code)).collect();
        assert_eq!(seen, [("make test", Some(2)), ("make", Some(0))]);
        assert!(history.was_imported(&host()).unwrap());
    }

    #[test]
    fn nothing_queued_is_lost_when_it_is_dropped() {
        let path = std::env::temp_dir()
            .join(format!("beerminal-background-history-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let mut history =
                BackgroundHistory::start(SqliteHistory::open(&path, 100).unwrap()).unwrap();
            for number in 0..50 {
                let id =
                    history.insert(&host(), &entry(&format!("echo {number}"), number)).unwrap();
                history.set_result(id, 0, 1).unwrap();
            }
        }
        let reopened = SqliteHistory::open(&path, 100).unwrap();
        let recent = reopened.recent(&host(), 100).unwrap();
        assert_eq!(recent.len(), 50);
        assert!(recent.iter().all(|entry| entry.exit_code == Some(0)));
        let _ = std::fs::remove_file(&path);
    }

    /// A store whose disk is full.
    struct Failing;

    impl HistoryStore for Failing {
        fn insert(&mut self, _host: &HostKey, _entry: &HistoryEntry) -> Result<i64, HistoryError> {
            Err(HistoryError("disk full".to_owned()))
        }

        fn set_result(&mut self, _id: i64, _code: i32, _millis: i64) -> Result<(), HistoryError> {
            Ok(())
        }

        fn recent(&self, host: &HostKey, limit: usize) -> Result<Vec<HistoryEntry>, HistoryError> {
            NoHistory.recent(host, limit)
        }

        fn delete_command(&mut self, _host: &HostKey, _command: &str) -> Result<(), HistoryError> {
            Ok(())
        }

        fn was_imported(&self, host: &HostKey) -> Result<bool, HistoryError> {
            NoHistory.was_imported(host)
        }

        fn import(
            &mut self,
            _host: &HostKey,
            _entries: &[HistoryEntry],
        ) -> Result<(), HistoryError> {
            Ok(())
        }
    }

    #[test]
    fn a_failed_write_is_reported_with_the_next_one() {
        let mut history = BackgroundHistory::start(Failing).unwrap();
        // The failed write may be known already when `insert` returns, or
        // only later; asking something waits until it has been tried.
        let first = history.insert(&host(), &entry("make", 1)).map(|_| ());
        history.recent(&host(), 1).unwrap();
        let second = history.delete_command(&host(), "x");
        let reported: Vec<HistoryError> =
            [first, second].into_iter().filter_map(Result::err).collect();
        assert_eq!(reported.len(), 1, "told once: {reported:?}");
        assert!(reported[0].to_string().contains("disk full"), "{reported:?}");
        history.recent(&host(), 1).unwrap();
        history.delete_command(&host(), "x").unwrap();
    }
}
