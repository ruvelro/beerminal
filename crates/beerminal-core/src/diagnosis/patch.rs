//! Turning a proposed file change into a checked plan.

use std::path::{Path, PathBuf};

use super::proposal::FilePatch;
use crate::ports::FileSystem;

/// Files larger than this are not patched.
const MAX_FILE_BYTES: u64 = 512 * 1024;

/// Why a proposed patch will not be applied.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatchError {
    #[error("the working directory is unknown")]
    NoWorkingDirectory,
    #[error("the file does not exist or cannot be read")]
    Unreadable,
    #[error("the file is outside the working directory")]
    OutsideWorkingDirectory,
    #[error("the file is not text or is too large")]
    NotText,
    #[error("the text to replace does not appear in the file")]
    NotFound,
    #[error("the text to replace appears more than once in the file")]
    Ambiguous,
}

/// A change that has been checked and is ready to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchPlan {
    /// The real location of the file, with symbolic links resolved.
    pub path: PathBuf,
    /// The file's contents when the plan was made; the writer refuses to
    /// write if they have changed since.
    pub original: String,
    pub updated: String,
    /// The replaced and replacing text, for showing the change.
    pub removed: String,
    pub added: String,
}

/// Checks `patch` against the file system and builds the plan.
///
/// The target must be an existing text file whose real location (after
/// resolving symbolic links and `..`) is inside the working directory, and
/// the text to replace must appear in it exactly once.
pub fn plan_patch(
    patch: &FilePatch,
    cwd: Option<&str>,
    files: &dyn FileSystem,
) -> Result<PatchPlan, PatchError> {
    let cwd = cwd.ok_or(PatchError::NoWorkingDirectory)?;
    let root = files.canonicalize(Path::new(cwd)).ok_or(PatchError::NoWorkingDirectory)?;
    let path =
        files.canonicalize(&Path::new(cwd).join(&patch.path)).ok_or(PatchError::Unreadable)?;
    if !path.starts_with(&root) || path == root {
        return Err(PatchError::OutsideWorkingDirectory);
    }
    let bytes = files.read(&path, MAX_FILE_BYTES).ok_or(PatchError::NotText)?;
    let original = String::from_utf8(bytes).map_err(|_| PatchError::NotText)?;
    if original.contains('\0') {
        return Err(PatchError::NotText);
    }
    match original.matches(&patch.find).count() {
        0 => Err(PatchError::NotFound),
        1 => Ok(PatchPlan {
            updated: original.replacen(&patch.find, &patch.replace, 1),
            path,
            original,
            removed: patch.find.clone(),
            added: patch.replace.clone(),
        }),
        _ => Err(PatchError::Ambiguous),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::completion::test_support::FakeFiles;

    fn files() -> FakeFiles {
        FakeFiles::with(&[
            ("/work/src/main.rs", "fn main() {\n    saluda(\n}\n"),
            ("/work/doble.txt", "a b a"),
            ("/work/binario.bin", "x\0y"),
            ("/etc/passwd", "root:x"),
            ("/work/enlace", "-> /etc/passwd"),
        ])
    }

    fn patch(path: &str, find: &str, replace: &str) -> FilePatch {
        FilePatch { path: path.to_owned(), find: find.to_owned(), replace: replace.to_owned() }
    }

    fn plan(path: &str, find: &str, replace: &str) -> Result<PatchPlan, PatchError> {
        plan_patch(&patch(path, find, replace), Some("/work"), &files())
    }

    #[test]
    fn a_unique_match_inside_the_project_is_planned() {
        let plan = plan("src/main.rs", "saluda(\n", "saluda();\n").unwrap();
        assert_eq!(plan.path, PathBuf::from("/work/src/main.rs"));
        assert_eq!(plan.updated, "fn main() {\n    saluda();\n}\n");
        assert_eq!(plan.original, "fn main() {\n    saluda(\n}\n");
    }

    #[test]
    fn paths_that_leave_the_working_directory_are_refused() {
        assert_eq!(plan("../etc/passwd", "root", "x"), Err(PatchError::OutsideWorkingDirectory));
        assert_eq!(plan("/etc/passwd", "root", "x"), Err(PatchError::OutsideWorkingDirectory));
        assert_eq!(
            plan("src/../../etc/passwd", "root", "x"),
            Err(PatchError::OutsideWorkingDirectory)
        );
        // A symbolic link pointing outside is judged by where it really leads.
        assert_eq!(plan("enlace", "root", "x"), Err(PatchError::OutsideWorkingDirectory));
    }

    #[test]
    fn missing_ambiguous_and_binary_targets_are_refused() {
        assert_eq!(plan("no-existe.rs", "a", "b"), Err(PatchError::Unreadable));
        assert_eq!(plan("src/main.rs", "no está", "b"), Err(PatchError::NotFound));
        assert_eq!(plan("doble.txt", "a", "c"), Err(PatchError::Ambiguous));
        assert_eq!(plan("binario.bin", "x", "z"), Err(PatchError::NotText));
        let no_cwd = plan_patch(&patch("src/main.rs", "a", "b"), None, &files());
        assert_eq!(no_cwd, Err(PatchError::NoWorkingDirectory));
    }
}
