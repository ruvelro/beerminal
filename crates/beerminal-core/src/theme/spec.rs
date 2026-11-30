//! Validation of themes read from outside the program.

use super::name::ThemeName;
use super::palette::Palette;
use super::theme::Theme;
use crate::screen::Rgb;

/// A theme as written by a user: every color still an unparsed string.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThemeSpec {
    pub foreground: String,
    pub background: String,
    pub cursor: String,
    pub selection: String,
    /// The 16 ANSI colors, normal then bright.
    pub ansi: Vec<String>,
}

/// Why a theme was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ThemeError {
    #[error("color \"{field}\" is not a #RRGGBB value")]
    InvalidColor { field: String },
    #[error("expected 16 ANSI colors, found {found}")]
    WrongAnsiCount { found: usize },
}

impl ThemeSpec {
    /// Checks every color and builds the theme.
    pub fn into_theme(self, name: ThemeName) -> Result<Theme, ThemeError> {
        let found = self.ansi.len();
        let mut ansi = [Rgb::new(0, 0, 0); 16];
        if found != ansi.len() {
            return Err(ThemeError::WrongAnsiCount { found });
        }
        for (index, (slot, text)) in ansi.iter_mut().zip(&self.ansi).enumerate() {
            *slot = parse_color(text, &format!("ansi[{index}]"))?;
        }
        let palette = Palette {
            foreground: parse_color(&self.foreground, "foreground")?,
            background: parse_color(&self.background, "background")?,
            cursor: parse_color(&self.cursor, "cursor")?,
            selection: parse_color(&self.selection, "selection")?,
            ansi,
        };
        Ok(Theme { name, palette })
    }
}

fn parse_color(text: &str, field: &str) -> Result<Rgb, ThemeError> {
    Rgb::from_hex(text).ok_or_else(|| ThemeError::InvalidColor {
        field: field.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_spec() -> ThemeSpec {
        ThemeSpec {
            foreground: "#ffffff".to_owned(),
            background: "#000000".to_owned(),
            cursor: "#ff0000".to_owned(),
            selection: "#333333".to_owned(),
            ansi: (0..16).map(|index| format!("#0000{index:02x}")).collect(),
        }
    }

    fn name() -> ThemeName {
        ThemeName::parse("test").unwrap()
    }

    #[test]
    fn valid_spec_becomes_a_theme() {
        let theme = valid_spec().into_theme(name()).unwrap();
        assert_eq!(theme.palette.cursor, Rgb::new(255, 0, 0));
        assert_eq!(theme.palette.ansi[15], Rgb::new(0, 0, 15));
    }

    #[test]
    fn bad_color_names_the_field() {
        let spec = ThemeSpec {
            cursor: "red".to_owned(),
            ..valid_spec()
        };
        let error = spec.into_theme(name()).unwrap_err();
        assert_eq!(
            error,
            ThemeError::InvalidColor {
                field: "cursor".to_owned()
            }
        );
    }

    #[test]
    fn ansi_list_must_have_sixteen_entries() {
        let mut spec = valid_spec();
        spec.ansi.pop();
        assert_eq!(
            spec.into_theme(name()).unwrap_err(),
            ThemeError::WrongAnsiCount { found: 15 }
        );
    }
}
