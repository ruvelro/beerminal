//! Applying individual settings with validation.

use super::settings::{Config, RemotePolicy};
use super::value::{ConfigError, ConfigValue};
use crate::theme::ThemeName;

impl Config {
    /// Sets the entry named `key` (for example `"font.size"`).
    ///
    /// On error the configuration is left untouched, so one bad entry never
    /// affects the others.
    pub fn apply(&mut self, key: &str, value: &ConfigValue) -> Result<(), ConfigError> {
        match key {
            "font.family" => self.font_family = font_family(key, value)?,
            "font.size" => {
                self.font_size = number_in(key, value, Self::MIN_FONT_SIZE, Self::MAX_FONT_SIZE)?;
            }
            "window.padding" => self.padding = number_in(key, value, 0.0, Self::MAX_PADDING)?,
            "scrollback.lines" => {
                let max = Self::MAX_SCROLLBACK_LINES as f32;
                self.scrollback_lines = number_in(key, value, 0.0, max)?.round() as usize;
            }
            "theme.name" => self.theme = theme_name(key, value)?,
            "theme.dark" => self.dark_theme = theme_name(key, value)?,
            "theme.light" => self.light_theme = theme_name(key, value)?,
            "theme.follow_system" => self.follow_system_appearance = flag(key, value)?,
            "paste.confirm" => self.confirm_paste = flag(key, value)?,
            "shell.program" => self.shell = Some(shell_program(key, value)?),
            "shell.integration" => self.shell_integration = flag(key, value)?,
            "editor.enabled" => self.editor = flag(key, value)?,
            "ssh.integration" => self.ssh_integration = remote_policy(key, value)?,
            "history.redact" => self.redact_history = flag(key, value)?,
            "history.entries" => {
                let max = Self::MAX_HISTORY_ENTRIES as f32;
                self.history_entries = number_in(key, value, 100.0, max)?.round() as usize;
            }
            _ => return Err(ConfigError::UnknownKey(key.to_owned())),
        }
        Ok(())
    }
}

fn text<'a>(key: &str, value: &'a ConfigValue) -> Result<&'a str, ConfigError> {
    match value {
        ConfigValue::Text(text) => Ok(text),
        _ => Err(ConfigError::invalid(key, "a text value")),
    }
}

fn flag(key: &str, value: &ConfigValue) -> Result<bool, ConfigError> {
    match value {
        ConfigValue::Flag(flag) => Ok(*flag),
        _ => Err(ConfigError::invalid(key, "true or false")),
    }
}

fn number_in(key: &str, value: &ConfigValue, min: f32, max: f32) -> Result<f32, ConfigError> {
    let out_of_range = || ConfigError::invalid(key, "a number within the allowed range");
    match value {
        ConfigValue::Number(number) if number.is_finite() => {
            let number = *number as f32;
            (min..=max).contains(&number).then_some(number).ok_or_else(out_of_range)
        }
        _ => Err(out_of_range()),
    }
}

fn font_family(key: &str, value: &ConfigValue) -> Result<String, ConfigError> {
    let family = text(key, value)?.trim();
    let valid = !family.is_empty() && family.len() <= 100 && !family.chars().any(char::is_control);
    valid.then(|| family.to_owned()).ok_or_else(|| ConfigError::invalid(key, "a font name"))
}

fn theme_name(key: &str, value: &ConfigValue) -> Result<ThemeName, ConfigError> {
    ThemeName::parse(text(key, value)?).ok_or_else(|| {
        ConfigError::invalid(key, "a theme name (lowercase letters, digits, - and _)")
    })
}

fn remote_policy(key: &str, value: &ConfigValue) -> Result<RemotePolicy, ConfigError> {
    match text(key, value)? {
        "ask" => Ok(RemotePolicy::Ask),
        "always" => Ok(RemotePolicy::Always),
        "never" => Ok(RemotePolicy::Never),
        _ => Err(ConfigError::invalid(key, "\"ask\", \"always\" or \"never\"")),
    }
}

fn shell_program(key: &str, value: &ConfigValue) -> Result<String, ConfigError> {
    let program = text(key, value)?;
    let valid = program.starts_with('/') && !program.chars().any(char::is_control);
    valid.then(|| program.to_owned()).ok_or_else(|| ConfigError::invalid(key, "an absolute path"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_value(raw: &str) -> ConfigValue {
        ConfigValue::Text(raw.to_owned())
    }

    #[test]
    fn valid_entries_are_applied() {
        let mut config = Config::default();
        config.apply("font.size", &ConfigValue::Number(15.0)).unwrap();
        config.apply("font.family", &text_value("JetBrains Mono")).unwrap();
        config.apply("theme.name", &text_value("dracula")).unwrap();
        config.apply("paste.confirm", &ConfigValue::Flag(false)).unwrap();
        config.apply("scrollback.lines", &ConfigValue::Number(500.0)).unwrap();
        assert_eq!(config.font_size, 15.0);
        assert_eq!(config.font_family, "JetBrains Mono");
        assert_eq!(config.theme.as_str(), "dracula");
        assert!(!config.confirm_paste);
        assert_eq!(config.scrollback_lines, 500);
    }

    #[test]
    fn invalid_entries_leave_the_configuration_untouched() {
        let mut config = Config::default();
        let cases = [
            ("font.size", ConfigValue::Number(500.0)),
            ("font.size", text_value("big")),
            ("font.size", ConfigValue::Number(f64::NAN)),
            ("font.family", text_value("  ")),
            ("theme.name", text_value("../../etc/passwd")),
            ("shell.program", text_value("zsh")),
            ("scrollback.lines", ConfigValue::Number(-1.0)),
            ("paste.confirm", text_value("yes")),
        ];
        for (key, value) in cases {
            assert!(config.apply(key, &value).is_err(), "{key} {value:?}");
        }
        assert_eq!(config, Config::default());
    }

    #[test]
    fn unknown_keys_are_reported() {
        let error = Config::default().apply("font.colour", &text_value("x")).unwrap_err();
        assert_eq!(error, ConfigError::UnknownKey("font.colour".to_owned()));
    }
}
