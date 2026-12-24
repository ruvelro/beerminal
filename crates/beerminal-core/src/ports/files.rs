//! Port for the few file system queries the core's features need.

use std::path::{Path, PathBuf};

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

    /// The last `max_bytes` of the file at `path` (all of it if it is
    /// smaller), starting at the beginning of a line; `None` if it cannot be
    /// read. The default only knows how to read whole files.
    fn read_tail(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
        self.read(path, max_bytes)
    }

    /// Up to `limit` entries of the directory at `path`, or `None` if it
    /// cannot be listed. Symbolic links to directories count as directories.
    fn list_dir(&self, path: &Path, limit: usize) -> Option<Vec<DirEntry>>;

    /// The real, absolute location of `path`, with symbolic links and `..`
    /// resolved; `None` if it does not exist. The default refuses, which is
    /// the safe answer for file systems that cannot tell.
    fn canonicalize(&self, _path: &Path) -> Option<PathBuf> {
        None
    }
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
