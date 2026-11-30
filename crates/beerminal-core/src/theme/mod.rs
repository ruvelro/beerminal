//! Themes: how abstract terminal colors become concrete ones.

mod builtin;
mod cursor;
mod name;
mod palette;
mod resolve;
mod spec;
#[allow(clippy::module_inception)]
mod theme;

pub use builtin::{builtin_theme, BUILTIN_THEME_NAMES, DEFAULT_DARK_THEME, DEFAULT_LIGHT_THEME};
pub use cursor::paint_block_cursor;
pub use name::ThemeName;
pub use palette::Palette;
pub use resolve::{resolve_cell_colors, ResolvedColors};
pub use spec::{ThemeError, ThemeSpec};
pub use theme::{Appearance, Theme, ThemeSet};
