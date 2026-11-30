//! Answers the highlighter's questions about commands and files.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use beerminal_core::highlight::{resolve_shell_path, Lookup};
use beerminal_core::ports::FileSystem;

/// Knowledge about the shell the user is typing into.
pub(super) struct ShellLookup<'a> {
    /// Names the shell reported as commands; empty until it has reported.
    pub names: &'a HashSet<String>,
    pub files: &'a dyn FileSystem,
    pub cwd: Option<&'a str>,
    pub home: Option<&'a Path>,
    /// Results of file checks made while editing this line, so that each
    /// word costs one file system query no matter how often it is redrawn.
    pub checked_paths: &'a RefCell<HashMap<String, bool>>,
}

impl Lookup for ShellLookup<'_> {
    fn is_command(&self, name: &str) -> Option<bool> {
        (!self.names.is_empty()).then(|| self.names.contains(name))
    }

    fn path_exists(&self, word: &str) -> bool {
        if let Some(known) = self.checked_paths.borrow().get(word) {
            return *known;
        }
        let exists = resolve_shell_path(word, self.cwd, self.home)
            .is_some_and(|path| self.files.exists(&path));
        self.checked_paths
            .borrow_mut()
            .insert(word.to_owned(), exists);
        exists
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A file system with one file, counting how often it is asked.
    struct OneFile(Cell<usize>);

    impl FileSystem for OneFile {
        fn exists(&self, path: &Path) -> bool {
            self.0.set(self.0.get() + 1);
            path == Path::new("/work/src")
        }

        fn read(&self, _path: &Path, _max_bytes: u64) -> Option<Vec<u8>> {
            None
        }

        fn list_dir(
            &self,
            _path: &Path,
            _limit: usize,
        ) -> Option<Vec<beerminal_core::ports::DirEntry>> {
            None
        }
    }

    #[test]
    fn commands_are_unknown_until_the_shell_reports_them() {
        let (files, cache) = (OneFile(Cell::new(0)), RefCell::new(HashMap::new()));
        let lookup = |names| ShellLookup {
            names,
            files: &files,
            cwd: None,
            home: None,
            checked_paths: &cache,
        };
        let (unreported, names) = (HashSet::new(), HashSet::from(["ls".to_owned()]));
        assert_eq!(lookup(&unreported).is_command("ls"), None);
        assert_eq!(lookup(&names).is_command("ls"), Some(true));
        assert_eq!(lookup(&names).is_command("nope"), Some(false));
    }

    #[test]
    fn each_path_is_checked_once() {
        let (files, cache, names) = (
            OneFile(Cell::new(0)),
            RefCell::new(HashMap::new()),
            HashSet::new(),
        );
        let lookup = ShellLookup {
            names: &names,
            files: &files,
            cwd: Some("/work"),
            home: None,
            checked_paths: &cache,
        };
        assert!(lookup.path_exists("src"));
        assert!(lookup.path_exists("src"));
        assert!(!lookup.path_exists("nada"));
        assert!(!lookup.path_exists("*.rs"));
        assert_eq!(
            files.0.get(),
            2,
            "the pattern is never looked up and repeats are cached"
        );
    }
}
