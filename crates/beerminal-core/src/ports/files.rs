//! Port for the few file system queries the core's features need.

use std::path::Path;

/// An entry of a directory listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

pub trait FileSystem {
    /// Whether a file or directory exists at `path`.
    fn exists(&self, path: &Path) -> bool;

    /// The contents of the file at `path`, or `None` if it cannot be read or
    /// is larger than `max_bytes`.
    fn read(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>>;

    /// Up to `limit` entries of the directory at `path`, or `None` if it
    /// cannot be listed. Symbolic links to directories count as directories.
    fn list_dir(&self, path: &Path, limit: usize) -> Option<Vec<DirEntry>>;
}

/// A file system with nothing in it. Used for shells on other machines,
/// whose paths must never be looked up on this one.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoFiles;

impl FileSystem for NoFiles {
    fn exists(&self, _path: &Path) -> bool {
        false
    }

    fn read(&self, _path: &Path, _max_bytes: u64) -> Option<Vec<u8>> {
        None
    }

    fn list_dir(&self, _path: &Path, _limit: usize) -> Option<Vec<DirEntry>> {
        None
    }
}
