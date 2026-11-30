//! File-backed implementation of the settings port.

use std::path::PathBuf;
use std::time::SystemTime;

use beerminal_core::config::Config;
use beerminal_core::ports::{Settings, SettingsSource};
use beerminal_core::theme::{Appearance, Theme, ThemeName, ThemeSet};

use crate::config_file::load_config;
use crate::paths::ConfigPaths;
use crate::theme_file::{load_theme, theme_path};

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
        Self {
            paths,
            watched: Vec::new(),
            stamp: Vec::new(),
        }
    }

    fn theme_or_default(&self, name: &ThemeName, warnings: &mut Vec<String>) -> Theme {
        load_theme(&self.paths.themes_dir, name).unwrap_or_else(|reason| {
            warnings.push(format!("theme \"{}\": {reason}", name.as_str()));
            Theme::default_dark()
        })
    }

    fn current_stamp(&self) -> Stamp {
        self.watched
            .iter()
            .map(|path| {
                std::fs::metadata(path)
                    .and_then(|meta| meta.modified())
                    .ok()
            })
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

        self.watched = vec![
            self.paths.config_file.clone(),
            theme_path(&self.paths.themes_dir, &dark_name),
            theme_path(&self.paths.themes_dir, &light_name),
        ];
        self.stamp = self.current_stamp();
        Settings {
            config,
            themes: ThemeSet { dark, light },
            warnings,
        }
    }

    fn changed(&self) -> bool {
        self.current_stamp() != self.stamp
    }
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
        fs::write(
            dir.path().join("config.toml"),
            "[theme]\nname = \"ghost\"\n",
        )
        .unwrap();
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

    fn path_of(dir: &TempDir) -> &Path {
        dir.path()
    }
}
