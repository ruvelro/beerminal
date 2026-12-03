//! Port for loading the user's configuration and themes.

use crate::config::{Config, ConfigValue};
use crate::theme::ThemeSet;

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
}
