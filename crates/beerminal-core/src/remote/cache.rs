//! A file system view built from the answers of a remote shell.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::query::Query;
use crate::ports::{DirEntry, FileSystem};

/// Queries are for one prompt; this bounds how many a single line can cause.
const MAX_QUERIES: usize = 48;

/// What is known about the remote machine's files while a line is edited.
///
/// Reading through [`FileSystem`] never waits: something not known yet is
/// reported as absent and noted down, and [`RemoteFiles::take_requests`]
/// returns what should be asked. Once the answers arrive the same read
/// succeeds, so callers simply try again.
#[derive(Debug, Default)]
pub struct RemoteFiles {
    /// Answers received: `None` means the remote said it does not exist.
    answers: HashMap<Query, Option<String>>,
    /// Queries sent and not answered yet, by request id.
    pending: HashMap<u64, Query>,
    /// Queries noticed as needed since the last `take_requests`.
    wanted: RefCell<Vec<Query>>,
    sent: usize,
    next_id: u64,
}

impl RemoteFiles {
    /// The requests to send now, as `(id, query)`, for everything that was
    /// looked up and is neither known nor already asked.
    pub fn take_requests(&mut self) -> Vec<(u64, Query)> {
        let mut requests = Vec::new();
        for query in self.wanted.take() {
            let known = self.answers.contains_key(&query)
                || self.pending.values().any(|pending| *pending == query);
            if known || self.sent >= MAX_QUERIES {
                continue;
            }
            self.sent += 1;
            self.next_id += 1;
            self.pending.insert(self.next_id, query.clone());
            requests.push((self.next_id, query));
        }
        requests
    }

    /// Records the answer to request `id`. Returns `false` for an id that
    /// was never asked, which is ignored.
    pub fn answer(&mut self, id: u64, data: Option<String>) -> bool {
        let Some(query) = self.pending.remove(&id) else { return false };
        self.answers.insert(query, data);
        true
    }

    /// Whether answers are still expected.
    #[must_use]
    pub fn is_waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The end of the file at `path`: `None` while the answer is not known
    /// (it is noted as wanted), `Some(None)` if the file cannot be read.
    #[must_use]
    pub fn tail(&self, path: &Path) -> Option<Option<&str>> {
        self.lookup(Query::Tail(path.to_path_buf())).map(Option::as_deref)
    }

    /// The answer to `query` if it is known; otherwise notes that it is wanted.
    fn lookup(&self, query: Query) -> Option<&Option<String>> {
        let answer = self.answers.get(&query);
        if answer.is_none() {
            self.wanted.borrow_mut().push(query);
        }
        answer
    }
}

impl FileSystem for RemoteFiles {
    fn exists(&self, path: &Path) -> bool {
        // Existence is answered from the listing of the parent directory.
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return path == Path::new("/");
        };
        let name = name.to_string_lossy();
        self.list_dir(parent, usize::MAX)
            .is_some_and(|entries| entries.iter().any(|entry| entry.name == name))
    }

    fn read(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
        let text = self.lookup(Query::Read(path.to_path_buf()))?.as_ref()?;
        (text.len() as u64 <= max_bytes).then(|| text.clone().into_bytes())
    }

    fn list_dir(&self, path: &Path, limit: usize) -> Option<Vec<DirEntry>> {
        let listing = self.lookup(Query::List(normalize(path)))?.as_ref()?;
        Some(
            listing
                .lines()
                .filter(|line| !line.is_empty())
                .take(limit)
                .map(|line| match line.strip_suffix('/') {
                    Some(name) => DirEntry { name: name.to_owned(), is_dir: true },
                    None => DirEntry { name: line.to_owned(), is_dir: false },
                })
                .collect(),
        )
    }
}

/// Removes a trailing slash so that `src` and `src/` share one answer.
fn normalize(path: &Path) -> PathBuf {
    path.components().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(path: &str) -> Query {
        Query::List(PathBuf::from(path))
    }

    #[test]
    fn unknown_things_are_absent_until_answered() {
        let mut files = RemoteFiles::default();
        assert_eq!(files.list_dir(Path::new("/srv/"), 10), None);
        assert_eq!(files.list_dir(Path::new("/srv"), 10), None, "asked once, not twice");
        let requests = files.take_requests();
        assert_eq!(requests, [(1, list("/srv"))]);
        assert!(files.is_waiting());

        assert!(files.answer(1, Some("www/\nnotas.txt\n.oculto".to_owned())));
        assert!(!files.is_waiting());
        let entries = files.list_dir(Path::new("/srv"), 10).unwrap();
        let names: Vec<(&str, bool)> =
            entries.iter().map(|e| (e.name.as_str(), e.is_dir)).collect();
        assert_eq!(names, [("www", true), ("notas.txt", false), (".oculto", false)]);
        assert!(files.take_requests().is_empty(), "known things are not asked again");
    }

    #[test]
    fn existence_comes_from_the_parent_listing() {
        let mut files = RemoteFiles::default();
        assert!(!files.exists(Path::new("/srv/www")));
        let (id, _) = files.take_requests().remove(0);
        files.answer(id, Some("www/\n".to_owned()));
        assert!(files.exists(Path::new("/srv/www")));
        assert!(!files.exists(Path::new("/srv/nada")));
        assert!(files.exists(Path::new("/")));
    }

    #[test]
    fn missing_directories_and_files_are_remembered_as_missing() {
        let mut files = RemoteFiles::default();
        files.read(Path::new("/etc/nada"), 100);
        let (id, query) = files.take_requests().remove(0);
        assert_eq!(query, Query::Read(PathBuf::from("/etc/nada")));
        files.answer(id, None);
        assert_eq!(files.read(Path::new("/etc/nada"), 100), None);
        assert!(files.take_requests().is_empty());
    }

    #[test]
    fn reads_respect_the_size_limit_and_unknown_answers_are_ignored() {
        let mut files = RemoteFiles::default();
        files.read(Path::new("/f"), 100);
        let (id, _) = files.take_requests().remove(0);
        assert!(!files.answer(id + 50, Some("forged".to_owned())));
        files.answer(id, Some("12345".to_owned()));
        assert_eq!(files.read(Path::new("/f"), 5).as_deref(), Some(&b"12345"[..]));
        assert_eq!(files.read(Path::new("/f"), 4), None);
    }

    #[test]
    fn the_number_of_queries_per_line_is_bounded() {
        let mut files = RemoteFiles::default();
        for index in 0..(MAX_QUERIES + 20) {
            files.list_dir(Path::new(&format!("/d{index}")), 1);
        }
        assert_eq!(files.take_requests().len(), MAX_QUERIES);
    }
}
