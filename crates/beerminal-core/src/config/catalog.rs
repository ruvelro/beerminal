//! The settings that can be listed and changed one by one, for a settings panel.

use super::settings::{AiProviderKind, Config, RemotePolicy};
use super::value::ConfigValue;

/// What kind of value a setting holds, which decides how it is edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    Flag,
    Number,
    Text,
    /// One of a fixed list of words.
    Choice(&'static [&'static str]),
}

/// One entry of the configuration, by its `section.name` key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingInfo {
    pub key: &'static str,
    pub kind: SettingKind,
    /// The setting may be left unset, to use whatever the program finds.
    pub optional: bool,
}

const fn required(key: &'static str, kind: SettingKind) -> SettingInfo {
    SettingInfo { key, kind, optional: false }
}

const fn optional(key: &'static str) -> SettingInfo {
    SettingInfo { key, kind: SettingKind::Text, optional: true }
}

const REMOTE_POLICIES: &[&str] = &["ask", "always", "never"];
const AI_PROVIDERS: &[&str] = &["none", "anthropic", "openai", "ollama", "openrouter", "chatgpt"];

/// Every setting except the snippets, in the order they are presented:
/// those of the same section (the part of the key before the dot, or a
/// group of them) are kept together.
pub const SETTINGS: &[SettingInfo] = &[
    required("font.family", SettingKind::Text),
    required("font.size", SettingKind::Number),
    required("font.line_height", SettingKind::Number),
    required("blocks.lines_before_output", SettingKind::Number),
    required("blocks.lines_after_output", SettingKind::Number),
    required("window.padding", SettingKind::Number),
    required("theme.name", SettingKind::Text),
    required("theme.follow_system", SettingKind::Flag),
    required("theme.dark", SettingKind::Text),
    required("theme.light", SettingKind::Text),
    required("tabs.always_show_bar", SettingKind::Flag),
    required("status_bar.show", SettingKind::Flag),
    required("session.restore", SettingKind::Flag),
    required("scrollback.lines", SettingKind::Number),
    required("bell.sound", SettingKind::Flag),
    required("notify.after_seconds", SettingKind::Number),
    required("paste.confirm", SettingKind::Flag),
    required("updates.check", SettingKind::Flag),
    optional("shell.program"),
    required("shell.integration", SettingKind::Flag),
    required("editor.enabled", SettingKind::Flag),
    optional("prompt.hide_modules"),
    required("ssh.integration", SettingKind::Choice(REMOTE_POLICIES)),
    required("history.redact", SettingKind::Flag),
    required("history.entries", SettingKind::Number),
    required("ai.provider", SettingKind::Choice(AI_PROVIDERS)),
    optional("ai.model"),
    optional("ai.endpoint"),
    required("ai.automatic", SettingKind::Flag),
];

impl AiProviderKind {
    /// The word that names this provider in the configuration.
    #[must_use]
    pub fn config_name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::Ollama => "ollama",
            Self::OpenRouter => "openrouter",
            Self::ChatGpt => "chatgpt",
        }
    }

    /// The account its API key is stored under, for providers that need one.
    #[must_use]
    pub fn key_account(self) -> Option<&'static str> {
        match self {
            Self::Anthropic | Self::OpenAi | Self::OpenRouter => Some(self.config_name()),
            Self::None | Self::Ollama | Self::ChatGpt => None,
        }
    }
}

impl Config {
    /// The current value of the setting `key`, in the form [`Config::apply`]
    /// takes it. An unset optional setting is an empty text.
    #[must_use]
    pub fn value_of(&self, key: &str) -> Option<ConfigValue> {
        let text = |text: &str| ConfigValue::Text(text.to_owned());
        let unset_or = |value: &Option<String>| text(value.as_deref().unwrap_or_default());
        let number = |number: f64| ConfigValue::Number(number);
        Some(match key {
            "font.family" => text(&self.font_family),
            "font.size" => number(f64::from(self.font_size)),
            "window.padding" => number(f64::from(self.padding)),
            "scrollback.lines" => number(self.scrollback_lines as f64),
            "font.line_height" => number(f64::from(self.line_height)),
            "prompt.hide_modules" => ConfigValue::Text(self.prompt_hidden_modules.join(", ")),
            "blocks.lines_before_output" => number(f64::from(self.lines_before_output)),
            "blocks.lines_after_output" => number(f64::from(self.lines_after_output)),
            "theme.name" => text(self.theme.as_str()),
            "theme.dark" => text(self.dark_theme.as_str()),
            "theme.light" => text(self.light_theme.as_str()),
            "theme.follow_system" => ConfigValue::Flag(self.follow_system_appearance),
            "paste.confirm" => ConfigValue::Flag(self.confirm_paste),
            "bell.sound" => ConfigValue::Flag(self.bell_sound),
            "shell.program" => unset_or(&self.shell),
            "shell.integration" => ConfigValue::Flag(self.shell_integration),
            "editor.enabled" => ConfigValue::Flag(self.editor),
            "ssh.integration" => text(match self.ssh_integration {
                RemotePolicy::Ask => "ask",
                RemotePolicy::Always => "always",
                RemotePolicy::Never => "never",
            }),
            "ai.provider" => text(self.ai_provider.config_name()),
            "ai.model" => unset_or(&self.ai_model),
            "ai.endpoint" => unset_or(&self.ai_endpoint),
            "ai.automatic" => ConfigValue::Flag(self.ai_automatic),
            "history.redact" => ConfigValue::Flag(self.redact_history),
            "history.entries" => number(self.history_entries as f64),
            "notify.after_seconds" => number(f64::from(self.notify_after_seconds)),
            "session.restore" => ConfigValue::Flag(self.restore_session),
            "updates.check" => ConfigValue::Flag(self.check_updates),
            "tabs.always_show_bar" => ConfigValue::Flag(self.tab_bar_always),
            "status_bar.show" => ConfigValue::Flag(self.status_bar),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_setting_reads_back_what_apply_accepts() {
        let defaults = Config::default();
        for setting in SETTINGS {
            let value = defaults.value_of(setting.key).unwrap_or_else(|| panic!("{}", setting.key));
            if setting.optional {
                assert_eq!(value, ConfigValue::Text(String::new()), "{}", setting.key);
                continue;
            }
            let mut config = defaults.clone();
            config.apply(setting.key, &value).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(config, defaults, "{}", setting.key);
        }
    }

    #[test]
    fn choices_are_the_words_apply_understands() {
        for setting in SETTINGS {
            let SettingKind::Choice(words) = setting.kind else { continue };
            for word in words {
                let mut config = Config::default();
                config.apply(setting.key, &ConfigValue::Text((*word).to_owned())).unwrap();
                assert_eq!(
                    config.value_of(setting.key),
                    Some(ConfigValue::Text((*word).to_owned()))
                );
            }
        }
    }

    #[test]
    fn only_hosted_providers_keep_a_key() {
        assert_eq!(AiProviderKind::Anthropic.key_account(), Some("anthropic"));
        assert_eq!(AiProviderKind::OpenAi.key_account(), Some("openai"));
        assert_eq!(AiProviderKind::OpenRouter.key_account(), Some("openrouter"));
        assert_eq!(AiProviderKind::ChatGpt.key_account(), None, "it signs in instead");
        assert_eq!(AiProviderKind::Ollama.key_account(), None);
        assert_eq!(AiProviderKind::None.key_account(), None);
    }
}
