//! Applying individual settings with validation.

use super::settings::{AiProviderKind, Config, RemotePolicy};
use super::value::{ConfigError, ConfigValue};
use crate::keys::BindingError;
use crate::snippet::Snippet;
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
            "font.line_height" => {
                self.line_height =
                    number_in(key, value, Self::MIN_LINE_HEIGHT, Self::MAX_LINE_HEIGHT)?;
            }
            "prompt.hide_modules" => self.prompt_hidden_modules = module_names(key, value)?,
            // The first form of the setting above, for that module alone.
            "prompt.hide_gcloud" => {
                let hidden = flag(key, value)?;
                self.prompt_hidden_modules.retain(|module| module != "gcloud");
                if hidden {
                    self.prompt_hidden_modules.push("gcloud".to_owned());
                }
            }
            "blocks.lines_before_output" => self.lines_before_output = spacing(key, value)?,
            "blocks.lines_after_output" => self.lines_after_output = spacing(key, value)?,
            // The first form of the two settings above: both or neither.
            "blocks.spacing" => {
                let rows = u16::from(flag(key, value)?);
                (self.lines_before_output, self.lines_after_output) = (rows, rows);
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
            "ai.provider" => self.ai_provider = ai_provider(key, value)?,
            "ai.model" => self.ai_model = Some(ai_model(key, value)?),
            "ai.endpoint" => self.ai_endpoint = Some(ai_endpoint(key, value)?),
            "ai.automatic" => self.ai_automatic = flag(key, value)?,
            "history.redact" => self.redact_history = flag(key, value)?,
            "history.entries" => {
                let max = Self::MAX_HISTORY_ENTRIES as f32;
                self.history_entries = number_in(key, value, 100.0, max)?.round() as usize;
            }
            "notify.after_seconds" => {
                let max = Self::MAX_NOTIFY_SECONDS as f32;
                self.notify_after_seconds = number_in(key, value, 0.0, max)?.round() as u32;
            }
            "bell.sound" => self.bell_sound = flag(key, value)?,
            "session.restore" => self.restore_session = flag(key, value)?,
            "updates.check" => self.check_updates = flag(key, value)?,
            "tabs.always_show_bar" => self.tab_bar_always = flag(key, value)?,
            "status_bar.show" => self.status_bar = flag(key, value)?,
            _ => match (key.strip_prefix("snippets."), key.strip_prefix("keys.")) {
                (Some(name), _) => self.add_snippet(key, name, value)?,
                (None, Some(action)) => self.bind_key(key, action, value)?,
                (None, None) => return Err(ConfigError::UnknownKey(key.to_owned())),
            },
        }
        Ok(())
    }
}

impl Config {
    /// Gives `action` the shortcut written in `value`.
    fn bind_key(
        &mut self,
        key: &str,
        action: &str,
        value: &ConfigValue,
    ) -> Result<(), ConfigError> {
        self.shortcuts.bind(action, text(key, value)?).map_err(|error| match error {
            BindingError::UnknownAction => ConfigError::UnknownKey(key.to_owned()),
            BindingError::BadChord => {
                ConfigError::invalid(key, "a shortcut with Command, such as \"cmd+shift+d\"")
            }
        })
    }

    /// Adds the snippet `name`, replacing one with the same name.
    fn add_snippet(
        &mut self,
        key: &str,
        name: &str,
        value: &ConfigValue,
    ) -> Result<(), ConfigError> {
        let snippet = Snippet::new(name, text(key, value)?)
            .ok_or_else(|| ConfigError::invalid(key, "a one-line command"))?;
        self.snippets.retain(|existing| existing.name != snippet.name);
        if self.snippets.len() >= Self::MAX_SNIPPETS {
            return Err(ConfigError::invalid(key, "fewer snippets"));
        }
        self.snippets.push(snippet);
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

/// Names of Starship modules, separated by commas or spaces.
fn module_names(key: &str, value: &ConfigValue) -> Result<Vec<String>, ConfigError> {
    let invalid = || ConfigError::invalid(key, "module names such as \"gcloud, aws\"");
    let is_name = |name: &&str| {
        name.len() <= 40
            && name.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
    };
    let listed = text(key, value)?.split([',', ' ']).filter(|name| !name.is_empty());
    let mut names: Vec<String> = Vec::new();
    for name in listed {
        if !is_name(&name) || names.len() == Config::MAX_HIDDEN_MODULES {
            return Err(invalid());
        }
        if !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
    }
    Ok(names)
}

/// A number of empty rows between the parts of a block.
fn spacing(key: &str, value: &ConfigValue) -> Result<u16, ConfigError> {
    let max = f32::from(Config::MAX_BLOCK_SPACING);
    Ok(number_in(key, value, 0.0, max)?.round() as u16)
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

fn ai_provider(key: &str, value: &ConfigValue) -> Result<AiProviderKind, ConfigError> {
    match text(key, value)? {
        "none" => Ok(AiProviderKind::None),
        "anthropic" => Ok(AiProviderKind::Anthropic),
        "openai" => Ok(AiProviderKind::OpenAi),
        "ollama" => Ok(AiProviderKind::Ollama),
        "openrouter" => Ok(AiProviderKind::OpenRouter),
        "chatgpt" => Ok(AiProviderKind::ChatGpt),
        _ => Err(ConfigError::invalid(
            key,
            "\"none\", \"anthropic\", \"openai\", \"ollama\", \"openrouter\" or \"chatgpt\"",
        )),
    }
}

fn ai_model(key: &str, value: &ConfigValue) -> Result<String, ConfigError> {
    let model = text(key, value)?.trim();
    let valid = !model.is_empty() && model.len() <= 100 && !model.chars().any(char::is_control);
    valid.then(|| model.to_owned()).ok_or_else(|| ConfigError::invalid(key, "a model name"))
}

/// An endpoint must be encrypted, unless it is on this machine: the request
/// carries the command, its output and possibly an API key.
fn ai_endpoint(key: &str, value: &ConfigValue) -> Result<String, ConfigError> {
    let endpoint = text(key, value)?.trim().trim_end_matches('/');
    let valid = endpoint_is_safe(endpoint)
        && endpoint.len() <= 300
        && !endpoint.chars().any(|ch| ch.is_control() || ch.is_whitespace());
    valid.then(|| endpoint.to_owned()).ok_or_else(|| {
        ConfigError::invalid(key, "an https:// address (http:// only for localhost)")
    })
}

/// Whether requests to `endpoint` are encrypted or stay on this machine.
/// The host is what the connection will really use: an address with a user
/// part ("http://localhost:x@example.com") names another machine, and none
/// is accepted.
fn endpoint_is_safe(endpoint: &str) -> bool {
    let (encrypted, rest) =
        match (endpoint.strip_prefix("https://"), endpoint.strip_prefix("http://")) {
            (Some(rest), _) => (true, rest),
            (None, Some(rest)) => (false, rest),
            (None, None) => return false,
        };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains(['@', '\\']) {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => match bracketed.split_once(']') {
            Some((host, port)) if port.is_empty() || port.starts_with(':') => host,
            _ => return false,
        },
        None => authority.split(':').next().unwrap_or_default(),
    };
    !host.is_empty() && (encrypted || matches!(host, "localhost" | "127.0.0.1" | "::1"))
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
    use crate::keys::AppCommand;

    fn text_value(raw: &str) -> ConfigValue {
        ConfigValue::Text(raw.to_owned())
    }

    #[test]
    fn shortcuts_are_changed_by_action_name() {
        let mut config = Config::default();
        config.apply("keys.new_tab", &text_value("cmd+shift+n")).unwrap();
        assert_eq!(config.shortcuts.label(AppCommand::NewTab).as_deref(), Some("⇧⌘N"));
        assert!(matches!(
            config.apply("keys.fly", &text_value("cmd+x")),
            Err(ConfigError::UnknownKey(_))
        ));
        assert!(config.apply("keys.copy", &text_value("ctrl+c")).is_err());
        assert!(config.apply("keys.copy", &ConfigValue::Flag(true)).is_err());
    }

    #[test]
    fn snippets_notifications_and_session_restore() {
        let mut config = Config::default();
        config.apply("snippets.logs", &text_value("ssh {{host}} tail -f /var/log/syslog")).unwrap();
        config.apply("snippets.logs", &text_value("journalctl -f")).unwrap();
        assert_eq!(config.snippets.len(), 1, "same name replaces");
        assert_eq!(config.snippets[0].command, "journalctl -f");
        assert!(config.apply("snippets.malo", &text_value("a\nb")).is_err());
        assert!(config.apply("snippets.malo", &ConfigValue::Number(1.0)).is_err());

        config.apply("notify.after_seconds", &ConfigValue::Number(0.0)).unwrap();
        assert_eq!(config.notify_after_seconds, 0);
        assert!(config.apply("notify.after_seconds", &ConfigValue::Number(-1.0)).is_err());
        config.apply("session.restore", &ConfigValue::Flag(false)).unwrap();
        assert!(!config.restore_session);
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
    fn ai_endpoints_must_be_encrypted_unless_local() {
        let mut config = Config::default();
        for good in [
            "https://api.example.com/v1/",
            "http://localhost:11434",
            "http://[::1]:8080",
            "http://127.0.0.1:8080/v1",
        ] {
            config.apply("ai.endpoint", &text_value(good)).unwrap();
        }
        assert_eq!(config.ai_endpoint.as_deref(), Some("http://127.0.0.1:8080/v1"));
        for bad in [
            "http://api.example.com",
            "http://localhost.evil.com",
            "http://localhost:x@evil.com",
            "http://localhost@evil.com/v1",
            "https://user:pass@api.example.com",
            "http://127.0.0.1\\@evil.com",
            "https://",
            "http://[::1",
            "http://[::1]evil.com",
            "ftp://x",
            "api.example.com",
            "https://a b",
        ] {
            assert!(config.apply("ai.endpoint", &text_value(bad)).is_err(), "{bad}");
        }
        config.apply("ai.provider", &text_value("anthropic")).unwrap();
        assert_eq!(config.ai_provider, AiProviderKind::Anthropic);
        assert!(config.apply("ai.provider", &text_value("skynet")).is_err());
    }

    #[test]
    fn unknown_keys_are_reported() {
        let error = Config::default().apply("font.colour", &text_value("x")).unwrap_err();
        assert_eq!(error, ConfigError::UnknownKey("font.colour".to_owned()));
    }
}
