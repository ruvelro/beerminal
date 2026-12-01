//! An in-memory file system for completion tests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::ports::{DirEntry, FileSystem};

/// Files by path; directories exist implicitly as their ancestors.
#[derive(Default)]
pub(crate) struct FakeFiles(BTreeMap<PathBuf, Vec<u8>>);

impl FakeFiles {
    pub(crate) fn with(files: &[(&str, &str)]) -> Self {
        Self(
            files
                .iter()
                .map(|(path, text)| (PathBuf::from(path), text.as_bytes().to_vec()))
                .collect(),
        )
    }
}

impl FileSystem for FakeFiles {
    fn exists(&self, path: &Path) -> bool {
        self.0.keys().any(|file| file.starts_with(path))
    }

    fn read(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
        self.0.get(path).filter(|bytes| bytes.len() as u64 <= max_bytes).cloned()
    }

    fn list_dir(&self, path: &Path, limit: usize) -> Option<Vec<DirEntry>> {
        let mut entries: Vec<DirEntry> = Vec::new();
        for file in self.0.keys() {
            let Ok(rest) = file.strip_prefix(path) else {
                continue;
            };
            let mut parts = rest.components();
            let Some(first) = parts.next() else { continue };
            let name = first.as_os_str().to_string_lossy().into_owned();
            if entries.iter().all(|entry| entry.name != name) {
                entries.push(DirEntry { name, is_dir: parts.next().is_some() });
            }
        }
        (!entries.is_empty()).then(|| entries.into_iter().take(limit).collect())
    }

    /// Resolves `..` lexically; a file whose content is `-> /target` acts as
    /// a symbolic link to that target.
    fn canonicalize(&self, path: &Path) -> Option<PathBuf> {
        let mut resolved = PathBuf::new();
        for component in path.components() {
            match component {
                std::path::Component::ParentDir => {
                    resolved.pop();
                }
                std::path::Component::CurDir => {}
                other => resolved.push(other),
            }
        }
        if let Some(target) = self.0.get(&resolved).and_then(|bytes| bytes.strip_prefix(b"-> ")) {
            return Some(PathBuf::from(String::from_utf8_lossy(target).into_owned()));
        }
        self.exists(&resolved).then_some(resolved)
    }
}
