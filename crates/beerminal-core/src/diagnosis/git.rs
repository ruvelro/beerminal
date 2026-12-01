//! The current git branch, read from the repository's files.

use std::path::Path;

use crate::ports::FileSystem;

const MAX_PARENTS: usize = 16;

/// The branch checked out in the repository containing `cwd`, if any.
#[must_use]
pub fn git_branch(cwd: &str, files: &dyn FileSystem) -> Option<String> {
    let mut directory = Path::new(cwd);
    for _ in 0..MAX_PARENTS {
        if let Some(head) = files.read(&directory.join(".git").join("HEAD"), 1024) {
            let head = String::from_utf8(head).ok()?;
            return head.trim().strip_prefix("ref: refs/heads/").map(str::to_owned);
        }
        directory = directory.parent()?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::completion::test_support::FakeFiles;

    #[test]
    fn the_branch_is_found_from_a_subdirectory() {
        let files = FakeFiles::with(&[
            ("/work/.git/HEAD", "ref: refs/heads/feature/login\n"),
            ("/work/src/a.rs", ""),
        ]);
        assert_eq!(git_branch("/work/src", &files).as_deref(), Some("feature/login"));
        assert_eq!(git_branch("/otro", &files), None);
    }

    #[test]
    fn a_detached_head_has_no_branch() {
        let files = FakeFiles::with(&[("/work/.git/HEAD", "3f329d8a\n")]);
        assert_eq!(git_branch("/work", &files), None);
    }
}
