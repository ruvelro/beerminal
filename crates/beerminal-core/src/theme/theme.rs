//! A named palette, and the pair of themes used for light and dark mode.

use super::builtin::DEFAULT_DARK_THEME;
use super::name::ThemeName;
use super::palette::Palette;

/// Whether the system (or a theme) is light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Dark,
    Light,
}

/// A complete color theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: ThemeName,
    pub palette: Palette,
}

impl Theme {
    /// The built-in dark theme, used whenever a requested theme is unavailable.
    #[must_use]
    pub fn default_dark() -> Self {
        Self {
            name: ThemeName::from_builtin(DEFAULT_DARK_THEME),
            palette: Palette::default_dark(),
        }
    }
}

/// The themes to use for each system appearance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeSet {
    pub dark: Theme,
    pub light: Theme,
}

impl ThemeSet {
    /// A set that shows the same theme regardless of the system appearance.
    #[must_use]
    pub fn single(theme: Theme) -> Self {
        Self {
            dark: theme.clone(),
            light: theme,
        }
    }

    #[must_use]
    pub fn for_appearance(&self, appearance: Appearance) -> &Theme {
        match appearance {
            Appearance::Dark => &self.dark,
            Appearance::Light => &self.light,
        }
    }
}
