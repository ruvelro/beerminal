//! Recognition of files whose content gets executed without being asked.

use std::path::Path;

/// Files the shell runs when it starts or enters a directory.
const SHELL_STARTUP: [&str; 12] = [
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".zlogout",
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".bash_logout",
    ".profile",
    ".envrc",
    "config.fish",
];

/// Why a change to the file at `path` deserves a second look, if it does.
///
/// A small change in one of these runs code later, or opens the machine to
/// someone: a model misled by a command's output could propose one. Like
/// the warning for commands, this is for the user's eyes, not a boundary.
#[must_use]
pub fn sensitive_file_reason(path: &Path) -> Option<&'static str> {
    let has = |folder: &str| path.components().any(|part| part.as_os_str() == folder);
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    if has(".ssh") {
        return Some("decide quién entra en tus máquinas y cómo te conectas");
    }
    if has(".git") || name == ".gitconfig" {
        return Some("git ejecuta lo que hay en su configuración y sus ganchos");
    }
    if SHELL_STARTUP.contains(&name) {
        return Some("la shell lo ejecuta sola al arrancar");
    }
    if has("LaunchAgents") || has(".github") {
        return Some("lo que contiene se ejecuta solo más adelante");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_that_run_by_themselves_are_flagged() {
        for path in [
            "/Users/ana/.zshrc",
            "/Users/ana/.ssh/authorized_keys",
            "/Users/ana/.ssh/config",
            "/work/.git/hooks/pre-commit",
            "/work/.git/config",
            "/Users/ana/.gitconfig",
            "/work/.envrc",
            "/Users/ana/.config/fish/config.fish",
            "/Users/ana/Library/LaunchAgents/x.plist",
            "/work/.github/workflows/ci.yml",
        ] {
            assert!(sensitive_file_reason(Path::new(path)).is_some(), "{path}");
        }
    }

    #[test]
    fn ordinary_files_are_not() {
        for path in ["/work/src/main.rs", "/work/zshrc.md", "/work/git/notes.txt", "/work/Makefile"]
        {
            assert_eq!(sensitive_file_reason(Path::new(path)), None, "{path}");
        }
    }
}
