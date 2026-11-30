//! Loading of themes: user files first, then the built-in ones.

use std::path::{Path, PathBuf};

use beerminal_core::theme::{builtin_theme, Theme, ThemeName, ThemeSpec};
use toml::{Table, Value};

use crate::text_file::{read_text_file, TextFile};

/// The file a user theme called `name` lives in. `ThemeName` guarantees the
/// result stays inside `themes_dir`.
pub(crate) fn theme_path(themes_dir: &Path, name: &ThemeName) -> PathBuf {
    themes_dir.join(format!("{}.toml", name.as_str()))
}

/// Finds the theme called `name`, or explains why it cannot be used.
pub(crate) fn load_theme(themes_dir: &Path, name: &ThemeName) -> Result<Theme, String> {
    match read_text_file(&theme_path(themes_dir, name)) {
        TextFile::Content(text) => parse_theme(&text, name),
        TextFile::Unreadable(reason) => Err(reason),
        TextFile::Missing => builtin_theme(name).ok_or_else(|| "theme not found".to_owned()),
    }
}

fn parse_theme(text: &str, name: &ThemeName) -> Result<Theme, String> {
    let table: Table = text
        .parse()
        .map_err(|error: toml::de::Error| error.message().to_owned())?;
    let color = |key: &str| {
        table
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let ansi = table
        .get("ansi")
        .and_then(Value::as_array)
        .map(|colors| {
            colors
                .iter()
                .map(|value| value.as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default();
    let spec = ThemeSpec {
        foreground: color("foreground"),
        background: color("background"),
        cursor: color("cursor"),
        selection: color("selection"),
        ansi,
    };
    spec.into_theme(name.clone())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use beerminal_core::screen::Rgb;

    fn name(raw: &str) -> ThemeName {
        ThemeName::parse(raw).unwrap()
    }

    fn theme_text() -> String {
        let ansi: Vec<String> = (0..16).map(|i| format!("\"#0000{i:02x}\"")).collect();
        format!(
            "foreground = \"#ffffff\"\nbackground = \"#101010\"\ncursor = \"#ff0000\"\n\
             selection = \"#333333\"\nansi = [{}]\n",
            ansi.join(", ")
        )
    }

    #[test]
    fn parses_a_complete_theme() {
        let theme = parse_theme(&theme_text(), &name("mine")).unwrap();
        assert_eq!(theme.palette.background, Rgb::new(16, 16, 16));
        assert_eq!(theme.name.as_str(), "mine");
    }

    #[test]
    fn missing_or_invalid_colors_are_rejected() {
        let broken = theme_text().replace("cursor = \"#ff0000\"\n", "");
        assert!(parse_theme(&broken, &name("mine"))
            .unwrap_err()
            .contains("cursor"));
        assert!(parse_theme("not toml [", &name("mine")).is_err());
    }

    #[test]
    fn falls_back_to_builtin_themes() {
        let dir = Path::new("/nonexistent/beerminal/themes");
        assert!(load_theme(dir, &name("dracula")).is_ok());
        assert!(load_theme(dir, &name("unknown")).is_err());
    }
}
