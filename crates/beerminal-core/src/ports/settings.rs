//! Port for loading the user's configuration and themes.

use crate::config::Config;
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
}
