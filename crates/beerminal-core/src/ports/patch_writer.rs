//! Port for writing a checked change to a file.

use std::path::Path;

pub trait PatchWriter {
    /// Replaces the contents of the file at `path` with `new`, but only if
    /// they are still exactly `expected`; otherwise nothing is written.
    /// The replacement is atomic and a copy of the old contents is kept.
    fn replace(&self, path: &Path, expected: &str, new: &str) -> Result<(), String>;
}
