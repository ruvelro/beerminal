//! Loading of `config.toml`.

use std::path::Path;

use beerminal_core::config::Config;
use toml::Table;

use crate::flatten::flatten;
use crate::text_file::{read_text_file, TextFile};

/// Reads the configuration file. Problems are added to `warnings`; every
/// entry that cannot be applied keeps its default.
pub(crate) fn load_config(path: &Path, warnings: &mut Vec<String>) -> Config {
    match read_text_file(path) {
        TextFile::Missing => Config::default(),
        TextFile::Unreadable(reason) => {
            warnings.push(format!("config.toml: {reason}"));
            Config::default()
        }
        TextFile::Content(text) => {
            let mut config = parse_config(&text, warnings);
            drop_missing_shell(&mut config, warnings);
            config
        }
    }
}

/// A shell that cannot be run would leave the window without a terminal:
/// it is said and the login shell is used instead.
fn drop_missing_shell(config: &mut Config, warnings: &mut Vec<String>) {
    let Some(program) = config.shell.as_deref() else {
        return;
    };
    if !is_executable_file(Path::new(program)) {
        warnings.push(format!("config.toml: shell.program \"{program}\" cannot be run"));
        config.shell = None;
    }
}

/// Whether `path` is a file that somebody may execute.
pub fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|data| data.is_file() && data.permissions().mode() & 0o111 != 0)
}

fn parse_config(text: &str, warnings: &mut Vec<String>) -> Config {
    let mut config = Config::default();
    let table: Table = match text.parse() {
        Ok(table) => table,
        Err(error) => {
            warnings.push(format!("config.toml: {}", error.message()));
            return config;
        }
    };
    for entry in flatten(&table) {
        let applied =
            entry.and_then(|(key, value)| config.apply(&key, &value).map_err(|e| e.to_string()));
        if let Err(problem) = applied {
            warnings.push(format!("config.toml: {problem}"));
        }
    }
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_entries_apply_and_bad_ones_only_warn() {
        let mut warnings = Vec::new();
        let text = "[font]\nsize = 15\nfamily = 3\n[theme]\nname = \"dracula\"\n[oops]\nx = 1\n";
        let config = parse_config(text, &mut warnings);
        assert_eq!(config.font_size, 15.0);
        assert_eq!(config.font_family, Config::default().font_family);
        assert_eq!(config.theme.as_str(), "dracula");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn a_shell_that_cannot_be_run_is_dropped_with_a_warning() {
        let mut warnings = Vec::new();
        let mut config = parse_config("[shell]\nprogram = \"/nonexistent/fish\"", &mut warnings);
        drop_missing_shell(&mut config, &mut warnings);
        assert_eq!(config.shell, None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");

        let mut config = parse_config("[shell]\nprogram = \"/bin/sh\"", &mut warnings);
        drop_missing_shell(&mut config, &mut warnings);
        assert_eq!(config.shell.as_deref(), Some("/bin/sh"));
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn syntax_errors_fall_back_to_defaults() {
        let mut warnings = Vec::new();
        assert_eq!(parse_config("[font\nsize = ", &mut warnings), Config::default());
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn missing_file_is_not_a_problem() {
        let mut warnings = Vec::new();
        let config = load_config(Path::new("/nonexistent/beerminal/config.toml"), &mut warnings);
        assert_eq!(config, Config::default());
        assert!(warnings.is_empty());
    }
}
