//! A file system whose answers never keep the caller waiting for long.
//!
//! The interface asks about files while the user types (does this path
//! exist, what is in this directory). On a local disk that takes
//! microseconds, but a network volume that has gone away can hold a single
//! question for minutes. Here every question runs on a worker thread and the
//! caller waits a short time at most; while the worker is stuck, questions
//! are answered at once with "unknown".

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use beerminal_core::ports::{DirEntry, FileSystem};

/// How long a question asked while typing may take.
const QUICK: Duration = Duration::from_millis(60);
/// How long reading a file may take: it happens once, not on every key.
const PATIENT: Duration = Duration::from_secs(2);

type Job = Box<dyn FnOnce() + Send>;

/// Wraps a file system so that its slow answers are given up on.
pub struct BoundedFileSystem {
    inner: Arc<dyn FileSystem + Send + Sync>,
    /// `None` if the worker thread could not be started: questions are then
    /// asked directly, as without this wrapper.
    jobs: Option<Mutex<Sender<Job>>>,
    /// Questions handed to the worker and not answered yet. Callers wait for
    /// theirs, so finding one here means the worker is held by a question
    /// that was given up on.
    unanswered: Arc<AtomicUsize>,
}

impl std::fmt::Debug for BoundedFileSystem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("BoundedFileSystem").finish_non_exhaustive()
    }
}

impl BoundedFileSystem {
    #[must_use]
    pub fn new(inner: Arc<dyn FileSystem + Send + Sync>) -> Self {
        let (jobs, queue) = channel::<Job>();
        let worker = std::thread::Builder::new().name("files".to_owned()).spawn(move || {
            for job in queue {
                job();
            }
        });
        Self {
            inner,
            jobs: worker.is_ok().then(|| Mutex::new(jobs)),
            unanswered: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Asks `question` and waits for its answer up to `patience`; `None` if
    /// it did not come in time or the worker is still busy with an old one.
    fn ask<T: Send + 'static>(
        &self,
        patience: Duration,
        question: impl FnOnce(&dyn FileSystem) -> T + Send + 'static,
    ) -> Option<T> {
        let Some(jobs) = &self.jobs else {
            return Some(question(self.inner.as_ref()));
        };
        if self.unanswered.load(Ordering::Acquire) > 0 {
            return None;
        }
        let (reply, answer) = channel();
        let inner = Arc::clone(&self.inner);
        let unanswered = Arc::clone(&self.unanswered);
        let job: Job = Box::new(move || {
            let found = question(inner.as_ref());
            // Counted as answered before the caller can ask the next one.
            unanswered.fetch_sub(1, Ordering::AcqRel);
            // Nobody may be listening any more; that is fine.
            let _ = reply.send(found);
        });
        self.unanswered.fetch_add(1, Ordering::AcqRel);
        if jobs.lock().ok().and_then(|jobs| jobs.send(job).ok()).is_none() {
            self.unanswered.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        answer.recv_timeout(patience).ok()
    }
}

impl FileSystem for BoundedFileSystem {
    fn exists(&self, path: &Path) -> bool {
        let path = path.to_owned();
        self.ask(QUICK, move |files| files.exists(&path)).unwrap_or(false)
    }

    fn read(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
        let path = path.to_owned();
        self.ask(PATIENT, move |files| files.read(&path, max_bytes)).flatten()
    }

    fn read_tail(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
        let path = path.to_owned();
        self.ask(PATIENT, move |files| files.read_tail(&path, max_bytes)).flatten()
    }

    fn list_dir(&self, path: &Path, limit: usize) -> Option<Vec<DirEntry>> {
        let path = path.to_owned();
        self.ask(QUICK, move |files| files.list_dir(&path, limit)).flatten()
    }

    fn canonicalize(&self, path: &Path) -> Option<PathBuf> {
        let path = path.to_owned();
        self.ask(PATIENT, move |files| files.canonicalize(&path)).flatten()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::sync::mpsc::{Receiver, SyncSender};
    use std::time::Instant;

    /// A file system that answers "/rapido" at once and anything else only
    /// when it is released.
    struct Volume {
        release: Mutex<Receiver<()>>,
    }

    impl FileSystem for Volume {
        fn exists(&self, path: &Path) -> bool {
            if path != Path::new("/rapido") {
                let _ = self.release.lock().unwrap().recv();
            }
            true
        }

        fn read(&self, _path: &Path, _max_bytes: u64) -> Option<Vec<u8>> {
            Some(b"hola".to_vec())
        }

        fn list_dir(&self, _path: &Path, _limit: usize) -> Option<Vec<DirEntry>> {
            Some(vec![DirEntry { name: "a".to_owned(), is_dir: false }])
        }
    }

    fn volume() -> (BoundedFileSystem, SyncSender<()>) {
        let (release, gate) = std::sync::mpsc::sync_channel(1);
        (BoundedFileSystem::new(Arc::new(Volume { release: Mutex::new(gate) })), release)
    }

    #[test]
    fn answers_pass_through_when_they_come_in_time() {
        let (files, _release) = volume();
        assert!(files.exists(Path::new("/rapido")));
        assert_eq!(files.read(Path::new("/rapido"), 10).as_deref(), Some(&b"hola"[..]));
        assert_eq!(files.list_dir(Path::new("/rapido"), 10).map(|entries| entries.len()), Some(1));
        assert_eq!(files.canonicalize(Path::new("/rapido")), None, "as the wrapped one says");
    }

    #[test]
    fn a_stuck_volume_costs_one_short_wait_and_then_nothing() {
        let (files, release) = volume();
        let started = Instant::now();
        assert!(!files.exists(Path::new("/red/colgada")), "unknown counts as missing");
        assert!(started.elapsed() < Duration::from_secs(1));

        // While the worker is held, even quick questions are not waited for.
        let started = Instant::now();
        for _ in 0..50 {
            assert!(!files.exists(Path::new("/rapido")));
            assert_eq!(files.list_dir(Path::new("/rapido"), 10), None);
        }
        assert!(started.elapsed() < QUICK, "no waiting at all");

        // Once the volume answers, everything works again.
        release.send(()).unwrap();
        let recovered = (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(5));
            files.exists(Path::new("/rapido"))
        });
        assert!(recovered);
    }
}
