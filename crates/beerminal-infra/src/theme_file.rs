//! Loading of themes: user files first, then the built-in ones.

use std::path::{Path, PathBuf};

use beerminal_core::theme::{builtin_theme, Theme, ThemeName, ThemeSpec};
use toml::{Table, Value};

use crate::text_file::{read_text_file, TextFile};
use crate::theme_import::{alacritty_spec, iterm_spec};

/// The files a user theme called `name` may live in, in order of
/// preference: a TOML file (Beerminal's own format or Alacritty's) or an
/// iTerm2 color scheme. `ThemeName` guarantees they stay inside `themes_dir`.
pub(crate) fn theme_paths(themes_dir: &Path, name: &ThemeName) -> [PathBuf; 2] {
    ["toml", "itermcolors"]
        .map(|extension| themes_dir.join(format!("{}.{extension}", name.as_str())))
}

/// Finds the theme called `name`, or explains why it cannot be used.
pub(crate) fn load_theme(themes_dir: &Path, name: &ThemeName) -> Result<Theme, String> {
    let [toml_file, iterm_file] = theme_paths(themes_dir, name);
    match read_text_file(&toml_file) {
        TextFile::Content(text) => return parse_theme(&text, name),
        TextFile::Unreadable(reason) => return Err(reason),
        TextFile::Missing => {}
    }
    match read_text_file(&iterm_file) {
        TextFile::Content(text) => checked(iterm_spec(&text), name),
        TextFile::Unreadable(reason) => Err(reason),
        TextFile::Missing => builtin_theme(name).ok_or_else(|| "theme not found".to_owned()),
    }
}

/// The theme written in `text`, the content of a file with `extension`.
pub(crate) fn theme_in(text: &str, extension: &str, name: &ThemeName) -> Result<Theme, String> {
    match extension {
        "itermcolors" => checked(iterm_spec(text), name),
        _ => parse_theme(text, name),
    }
}

fn checked(spec: ThemeSpec, name: &ThemeName) -> Result<Theme, String> {
    spec.into_theme(name.clone()).map_err(|error| error.to_string())
}

fn parse_theme(text: &str, name: &ThemeName) -> Result<Theme, String> {
    let table: Table = text.parse().map_err(|error: toml::de::Error| error.message().to_owned())?;
    if let Some(imported) = alacritty_spec(&table) {
        return checked(imported, name);
    }
    let color = |key: &str| table.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let ansi = table
        .get("ansi")
        .and_then(Value::as_array)
        .map(|colors| {
            colors.iter().map(|value| value.as_str().unwrap_or_default().to_owned()).collect()
        })
        .unwrap_or_default();
    let spec = ThemeSpec {
        foreground: color("foreground"),
        background: color("background"),
        cursor: color("cursor"),
        selection: color("selection"),
        ansi,
    };
    checked(spec, name)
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
        assert!(parse_theme(&broken, &name("mine")).unwrap_err().contains("cursor"));
        assert!(parse_theme("not toml [", &name("mine")).is_err());
    }

    #[test]
    fn themes_of_other_terminals_are_read_from_the_folder() {
        let dir =
            std::env::temp_dir().join(format!("beerminal-test-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let alacritty = "[colors.primary]\nbackground = '#000000'\nforeground = '#ffffff'\n";
        std::fs::write(dir.join("ala.toml"), alacritty).unwrap();
        std::fs::write(dir.join("iterm.itermcolors"), "<plist></plist>").unwrap();

        let incomplete = load_theme(&dir, &name("ala")).unwrap_err();
        assert!(incomplete.contains("ansi"), "{incomplete}");
        assert!(load_theme(&dir, &name("iterm")).unwrap_err().contains("ansi"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn falls_back_to_builtin_themes() {
        let dir = Path::new("/nonexistent/beerminal/themes");
        assert!(load_theme(dir, &name("dracula")).is_ok());
        assert!(load_theme(dir, &name("unknown")).is_err());
    }
}
