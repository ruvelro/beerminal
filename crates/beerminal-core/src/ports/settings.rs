//! Port for loading the user's configuration and themes.

use std::path::Path;

use crate::config::{Config, ConfigValue};
use crate::theme::{Theme, ThemeName, ThemeSet};

/// Everything read from the user's configuration, already validated.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub config: Config,
    pub themes: ThemeSet,
    /// Human-readable problems found while loading; defaults were used for them.
    pub warnings: Vec<String>,
}

pub trait SettingsSource {
    /// Loads the settings. Never fails: invalid or missing entries fall back to defaults.
    fn load(&mut self) -> Settings;

    /// Whether the stored settings changed since the last [`SettingsSource::load`].
    fn changed(&self) -> bool;

    /// Stores one setting (`None` removes it, going back to its default)
    /// and leaves the rest of the user's configuration as it is. The
    /// caller validates the value first; the error is a reason to show.
    fn save(&mut self, key: &str, value: Option<&ConfigValue>) -> Result<(), String>;

    /// The themes that can be chosen: the user's first, then the built-in ones.
    fn theme_names(&self) -> Vec<ThemeName>;

    /// The theme called `name`, if there is one that can be used.
    fn theme(&self, name: &ThemeName) -> Option<Theme>;

    /// Whether `file` is of a kind that may hold a theme.
    fn may_be_theme(&self, file: &Path) -> bool;

    /// Adds the color scheme in `file` (Beerminal's, Alacritty's or iTerm2's)
    /// to the user's themes and returns the name it got. The error is a
    /// reason to show.
    fn import_theme(&mut self, file: &Path) -> Result<ThemeName, String>;
}
