//! Resolution of a word of the command line to a file system path.

use std::path::{Path, PathBuf};

const MAX_PATH_LEN: usize = 4096;

/// Returns the path that `word` refers to, as the shell would resolve it
/// from `cwd`, or `None` if the word cannot be a plain path (it contains
/// patterns or expansions, or there is not enough information).
#[must_use]
pub fn resolve_shell_path(word: &str, cwd: Option<&str>, home: Option<&Path>) -> Option<PathBuf> {
    let plain = !word.is_empty()
        && word.len() <= MAX_PATH_LEN
        && !word.contains(['*', '?', '[', '$', '`', '\0', '\n']);
    if !plain {
        return None;
    }
    let unescaped = word.replace('\\', "");
    if unescaped == "~" {
        return home.map(Path::to_path_buf);
    }
    if let Some(rest) = unescaped.strip_prefix("~/") {
        return home.map(|home| home.join(rest));
    }
    if unescaped.starts_with('~') {
        return None;
    }
    let path = Path::new(&unescaped);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    cwd.map(|cwd| Path::new(cwd).join(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(word: &str) -> Option<PathBuf> {
        resolve_shell_path(word, Some("/work/proj"), Some(Path::new("/Users/ana")))
    }

    #[test]
    fn relative_absolute_and_home_paths() {
        assert_eq!(
            resolve("src/main.rs"),
            Some(PathBuf::from("/work/proj/src/main.rs"))
        );
        assert_eq!(resolve("/etc/hosts"), Some(PathBuf::from("/etc/hosts")));
        assert_eq!(resolve("~"), Some(PathBuf::from("/Users/ana")));
        assert_eq!(
            resolve("~/notas.txt"),
            Some(PathBuf::from("/Users/ana/notas.txt"))
        );
        assert_eq!(
            resolve(r"mi\ carpeta"),
            Some(PathBuf::from("/work/proj/mi carpeta"))
        );
    }

    #[test]
    fn patterns_expansions_and_other_users_are_not_resolved() {
        for word in ["*.rs", "file?", "$HOME/x", "~otro/x", "", "a[1]", "`pwd`"] {
            assert_eq!(resolve(word), None, "{word}");
        }
    }

    #[test]
    fn missing_context_gives_no_answer() {
        assert_eq!(resolve_shell_path("src", None, None), None);
        assert_eq!(resolve_shell_path("~/x", Some("/"), None), None);
        assert_eq!(
            resolve_shell_path("/abs", None, None),
            Some(PathBuf::from("/abs"))
        );
    }
}
