//! Where Beerminal keeps its files.

use std::path::{Path, PathBuf};

/// Locations of the user's configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPaths {
    pub config_file: PathBuf,
    pub themes_dir: PathBuf,
}

impl ConfigPaths {
    /// The standard layout under `~/.config/beerminal`.
    #[must_use]
    pub fn under_home(home: &Path) -> Self {
        Self::in_dir(&home.join(".config").join("beerminal"))
    }

    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        Self { config_file: dir.join("config.toml"), themes_dir: dir.join("themes") }
    }
}

/// Locations of files Beerminal writes for itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataPaths {
    /// Where the zsh integration scripts are installed.
    pub zsh_integration_dir: PathBuf,
    /// The command history database.
    pub history_db: PathBuf,
    /// Copies of files replaced by applied patches.
    pub patch_backups: PathBuf,
    /// The tabs open when the window was last closed.
    pub window_state: PathBuf,
    /// Beerminal's copy of the Starship configuration, when it changes it.
    pub starship_config: PathBuf,
    /// The ChatGPT sign-in (owner-only file).
    pub chatgpt_credentials: PathBuf,
}

impl DataPaths {
    /// The standard layout under `~/Library/Application Support/beerminal`.
    #[must_use]
    pub fn under_home(home: &Path) -> Self {
        let data = home.join("Library").join("Application Support").join("beerminal");
        Self {
            zsh_integration_dir: data.join("shell").join("zsh"),
            history_db: data.join("history.db"),
            patch_backups: data.join("backups"),
            window_state: data.join("window-state"),
            starship_config: data.join("shell").join("starship.toml"),
            chatgpt_credentials: data.join("chatgpt.json"),
        }
    }
}
