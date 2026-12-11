//! File-backed implementation of the settings port.

use crate::atomic_write::{write_atomically, Access};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use beerminal_core::config::{Config, ConfigValue};
use beerminal_core::ports::{Settings, SettingsSource};
use beerminal_core::theme::{Appearance, Theme, ThemeName, ThemeSet};

use crate::config_edit::with_entry;
use crate::config_file::load_config;
use crate::paths::ConfigPaths;
use crate::text_file::{read_text_file, TextFile};
use crate::theme_file::{load_theme, theme_paths};
use crate::theme_library::{import_theme, may_be_theme, theme_names};

/// Modification times of the files the current settings came from.
type Stamp = Vec<Option<SystemTime>>;

/// Settings read from `config.toml` and the themes directory.
#[derive(Debug)]
pub struct FileSettings {
    paths: ConfigPaths,
    watched: Vec<PathBuf>,
    stamp: Stamp,
}

impl FileSettings {
    #[must_use]
    pub fn new(paths: ConfigPaths) -> Self {
        Self { paths, watched: Vec::new(), stamp: Vec::new() }
    }

    fn theme_or_default(&self, name: &ThemeName, warnings: &mut Vec<String>) -> Theme {
        load_theme(&self.paths.themes_dir, name).unwrap_or_else(|reason| {
            warnings.push(format!("theme \"{}\": {reason}", name.as_str()));
            Theme::default_dark()
        })
    }

    /// A theme setting must name a theme that can be loaded, so that a
    /// typo is not written to the file only to be warned about afterwards.
    fn check_theme(&self, key: &str, value: Option<&ConfigValue>) -> Result<(), String> {
        let Some(ConfigValue::Text(raw)) = value else { return Ok(()) };
        if !matches!(key, "theme.name" | "theme.dark" | "theme.light") {
            return Ok(());
        }
        let Some(name) = ThemeName::parse(raw) else { return Ok(()) };
        load_theme(&self.paths.themes_dir, &name)
            .map(|_| ())
            .map_err(|reason| format!("el tema «{raw}» no se puede usar: {reason}"))
    }

    fn current_stamp(&self) -> Stamp {
        self.watched
            .iter()
            .map(|path| std::fs::metadata(path).and_then(|meta| meta.modified()).ok())
            .collect()
    }
}

impl SettingsSource for FileSettings {
    fn load(&mut self) -> Settings {
        let mut warnings = Vec::new();
        let config: Config = load_config(&self.paths.config_file, &mut warnings);

        let dark_name = config.theme_for(Appearance::Dark).clone();
        let light_name = config.theme_for(Appearance::Light).clone();
        let dark = self.theme_or_default(&dark_name, &mut warnings);
        let light = if light_name == dark_name {
            dark.clone()
        } else {
            self.theme_or_default(&light_name, &mut warnings)
        };

        self.watched = vec![self.paths.config_file.clone()];
        for name in [&dark_name, &light_name] {
            self.watched.extend(theme_paths(&self.paths.themes_dir, name));
        }
        self.stamp = self.current_stamp();
        Settings { config, themes: ThemeSet { dark, light }, warnings }
    }

    fn changed(&self) -> bool {
        self.current_stamp() != self.stamp
    }

    fn save(&mut self, key: &str, value: Option<&ConfigValue>) -> Result<(), String> {
        self.check_theme(key, value)?;
        let file = &self.paths.config_file;
        let current = match read_text_file(file) {
            TextFile::Content(text) => text,
            TextFile::Missing => String::new(),
            TextFile::Unreadable(reason) => return Err(reason),
        };
        let edited = with_entry(&current, key, value)?;
        if edited == current || (current.is_empty() && edited.trim().is_empty()) {
            return Ok(());
        }
        replace_file(file, &edited).map_err(|error| error.to_string())
    }

    fn theme_names(&self) -> Vec<ThemeName> {
        theme_names(&self.paths.themes_dir)
    }

    fn theme(&self, name: &ThemeName) -> Option<Theme> {
        load_theme(&self.paths.themes_dir, name).ok()
    }

    fn may_be_theme(&self, file: &Path) -> bool {
        may_be_theme(file)
    }

    fn import_theme(&mut self, file: &Path) -> Result<ThemeName, String> {
        import_theme(&self.paths.themes_dir, file)
    }
}

/// Writes next to the file and renames over it: a reader sees the old
/// content or the new, never half of it.
fn replace_file(file: &std::path::Path, content: &str) -> std::io::Result<()> {
    if let Some(directory) = file.parent() {
        std::fs::create_dir_all(directory)?;
    }
    // Keeps the permissions the user gave the file, if it exists.
    write_atomically(file, content.as_bytes(), Access::AsBefore)
}

#[cfg(test)]
mod tests {
    use super::*;
    use beerminal_core::theme::DEFAULT_DARK_THEME;
    use std::fs;
    use std::path::Path;

    /// A fresh directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("beerminal-test-{label}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("themes")).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn without_files_everything_is_default() {
        let dir = TempDir::new("defaults");
        let mut source = FileSettings::new(ConfigPaths::in_dir(path_of(&dir)));
        let settings = source.load();
        assert_eq!(settings.config, Config::default());
        assert_eq!(settings.themes.dark.name.as_str(), DEFAULT_DARK_THEME);
        assert!(settings.warnings.is_empty());
        assert!(!source.changed());
    }

    #[test]
    fn unknown_theme_warns_and_uses_the_default() {
        let dir = TempDir::new("unknown-theme");
        fs::write(dir.path().join("config.toml"), "[theme]\nname = \"ghost\"\n").unwrap();
        let settings = FileSettings::new(ConfigPaths::in_dir(dir.path())).load();
        assert_eq!(settings.themes.dark.name.as_str(), DEFAULT_DARK_THEME);
        assert_eq!(settings.warnings.len(), 1);
        assert!(settings.warnings[0].contains("ghost"));
    }

    #[test]
    fn following_the_system_loads_two_themes() {
        let dir = TempDir::new("follow");
        let text = "[theme]\nfollow_system = true\ndark = \"dracula\"\n";
        fs::write(dir.path().join("config.toml"), text).unwrap();
        let settings = FileSettings::new(ConfigPaths::in_dir(dir.path())).load();
        assert_eq!(settings.themes.dark.name.as_str(), "dracula");
        assert_eq!(settings.themes.light.name.as_str(), "beerminal-light");
    }

    #[test]
    fn creating_the_config_file_is_detected() {
        let dir = TempDir::new("changed");
        let mut source = FileSettings::new(ConfigPaths::in_dir(dir.path()));
        source.load();
        assert!(!source.changed());
        fs::write(dir.path().join("config.toml"), "[font]\nsize = 16\n").unwrap();
        assert!(source.changed());
        assert_eq!(source.load().config.font_size, 16.0);
        assert!(!source.changed());
    }

    #[test]
    fn saving_creates_the_file_and_changes_only_that_entry() {
        let dir = TempDir::new("save");
        let nested = dir.path().join("not-yet").join("there");
        let mut source = FileSettings::new(ConfigPaths::in_dir(&nested));
        source.load();
        source.save("font.size", Some(&ConfigValue::Number(16.0))).unwrap();
        assert!(source.changed());
        source.save("ai.model", Some(&ConfigValue::Text("m".to_owned()))).unwrap();
        assert_eq!(
            fs::read_to_string(nested.join("config.toml")).unwrap(),
            "[font]\nsize = 16\n\n[ai]\nmodel = \"m\"\n"
        );
        source.save("ai.model", None).unwrap();
        let settings = source.load();
        assert_eq!(settings.config.font_size, 16.0);
        assert_eq!(settings.config.ai_model, None);
        assert!(settings.warnings.is_empty());
    }

    #[test]
    fn a_theme_that_does_not_exist_is_not_saved() {
        let dir = TempDir::new("save-theme");
        let mut source = FileSettings::new(ConfigPaths::in_dir(dir.path()));
        let ghost = ConfigValue::Text("ghost".to_owned());
        let refused = source.save("theme.name", Some(&ghost)).unwrap_err();
        assert!(refused.contains("ghost"));
        assert!(!dir.path().join("config.toml").exists());
        source.save("theme.dark", Some(&ConfigValue::Text("dracula".to_owned()))).unwrap();
        source.save("theme.name", None).unwrap();
    }

    fn path_of(dir: &TempDir) -> &Path {
        dir.path()
    }
}
