//! The settings panel (⌘,): every setting, listed by sections and changed
//! in place.

use beerminal_core::config::{Config, ConfigValue, SettingInfo, SettingKind, SETTINGS};
use beerminal_core::keys::{Key, KeyPress, NamedKey};
use beerminal_core::screen::{PanelLine, PanelTone};

use super::keyboard::typed_text;
use super::settings_text as text;

const MAX_VISIBLE: usize = 16;
const LABEL_WIDTH: usize = 44;
/// Settings are indented under the name of their section.
const INDENT: &str = "  ";
/// The API key is shown after this setting.
const KEY_FOLLOWS: &str = "ai.endpoint";
const MAX_INPUT_CHARS: usize = 512;

/// A line of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Setting(&'static SettingInfo),
    /// The provider's API key: kept in the Keychain, not in the configuration.
    ApiKey,
    /// Signing in to the provider's account through the browser.
    Account,
}

/// What the user asked for with a key.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SettingsAction {
    Stay,
    Close,
    /// Store this setting; `None` goes back to its default.
    Save {
        key: &'static str,
        value: Option<ConfigValue>,
    },
    StoreKey(String),
    SignIn,
    SignOut,
}

/// The settings panel while it is open.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct SettingsPanel {
    selected: usize,
    /// The value being typed for the selected row.
    editing: Option<String>,
    /// How the last change went.
    status: Option<(String, PanelTone)>,
    /// Whether the Keychain has a key for the configured provider.
    pub(super) key_stored: bool,
    /// What the account row says; `None` if the provider has no sign-in.
    pub(super) account: Option<String>,
}

fn rows() -> Vec<Row> {
    let mut rows = Vec::with_capacity(SETTINGS.len() + 2);
    for setting in SETTINGS {
        rows.push(Row::Setting(setting));
        if setting.key == KEY_FOLLOWS {
            rows.push(Row::ApiKey);
            rows.push(Row::Account);
        }
    }
    rows
}

impl Row {
    fn section(self) -> &'static str {
        match self {
            Self::Setting(setting) => text::section(setting.key),
            Self::ApiKey | Self::Account => text::AI_SECTION,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Setting(setting) => text::label(setting.key),
            Self::ApiKey => text::API_KEY_LABEL,
            Self::Account => text::ACCOUNT_LABEL,
        }
    }
}

/// The first row of the section after the one `selected` is in; after the
/// last section, the first row of all.
fn next_section(rows: &[Row], selected: usize) -> usize {
    let current = rows.get(selected).map(|row| row.section());
    let later = rows.iter().skip(selected).position(|row| Some(row.section()) != current);
    later.map_or(0, |offset| selected + offset)
}

impl SettingsPanel {
    pub(super) fn new(key_stored: bool, account: Option<String>) -> Self {
        Self { key_stored, account, ..Self::default() }
    }

    /// Says that something is under way.
    pub(super) fn working(&mut self, message: &str) {
        self.status = Some((message.to_owned(), PanelTone::Muted));
    }

    pub(super) fn succeeded(&mut self, message: &str) {
        self.status = Some((message.to_owned(), PanelTone::Added));
    }

    pub(super) fn failed(&mut self, message: String) {
        self.status = Some((message, PanelTone::Warning));
    }

    /// Adds typed, composed or pasted text to the value being edited.
    pub(super) fn insert(&mut self, typed: &str) {
        if let Some(input) = &mut self.editing {
            let room = MAX_INPUT_CHARS.saturating_sub(input.chars().count());
            input.extend(typed.chars().filter(|ch| !ch.is_control()).take(room));
        }
    }

    /// Handles a key and says what the window must do about it.
    pub(super) fn key(&mut self, press: &KeyPress, config: &Config) -> SettingsAction {
        self.status = None;
        let rows = rows();
        let Some(row) = rows.get(self.selected).copied() else {
            return SettingsAction::Close;
        };
        if self.editing.is_some() {
            return self.editing_key(press, row);
        }
        match press.key {
            Key::Named(NamedKey::Escape) => return SettingsAction::Close,
            Key::Named(NamedKey::Up) => self.selected = self.selected.saturating_sub(1),
            Key::Named(NamedKey::Down) => self.selected = (self.selected + 1).min(rows.len() - 1),
            Key::Named(NamedKey::Tab) => self.selected = next_section(&rows, self.selected),
            Key::Named(NamedKey::Enter) | Key::Char(' ') => return self.change(row, config),
            Key::Named(NamedKey::Backspace | NamedKey::Delete)
                if row == Row::Account && self.account.is_some() =>
            {
                return SettingsAction::SignOut;
            }
            _ => {}
        }
        SettingsAction::Stay
    }

    /// Enter on a row: flags and choices change at once, the rest are typed.
    fn change(&mut self, row: Row, config: &Config) -> SettingsAction {
        let setting = match row {
            Row::Setting(setting) => setting,
            Row::ApiKey if config.ai_provider.key_account().is_none() => {
                self.failed(text::KEY_NOT_NEEDED.to_owned());
                return SettingsAction::Stay;
            }
            Row::ApiKey => return self.edit(String::new()),
            Row::Account if self.account.is_none() => {
                self.failed(text::NO_SIGN_IN.to_owned());
                return SettingsAction::Stay;
            }
            Row::Account => return SettingsAction::SignIn,
        };
        let save = |value| SettingsAction::Save { key: setting.key, value: Some(value) };
        match (setting.kind, config.value_of(setting.key)) {
            (SettingKind::Flag, Some(ConfigValue::Flag(on))) => save(ConfigValue::Flag(!on)),
            (SettingKind::Choice(words), Some(ConfigValue::Text(current))) => {
                let position = words.iter().position(|word| *word == current).unwrap_or(0);
                let next = words[(position + 1) % words.len()];
                save(ConfigValue::Text(next.to_owned()))
            }
            (_, Some(ConfigValue::Number(number))) => self.edit(number.to_string()),
            (_, Some(ConfigValue::Text(current))) => self.edit(current),
            _ => SettingsAction::Stay,
        }
    }

    fn edit(&mut self, current: String) -> SettingsAction {
        self.editing = Some(current);
        SettingsAction::Stay
    }

    fn editing_key(&mut self, press: &KeyPress, row: Row) -> SettingsAction {
        match press.key {
            Key::Named(NamedKey::Escape) => self.editing = None,
            Key::Named(NamedKey::Enter) => {
                let input = self.editing.take().unwrap_or_default();
                return self.typed(row, input.trim());
            }
            Key::Named(NamedKey::Backspace) => {
                if let Some(input) = &mut self.editing {
                    input.pop();
                }
            }
            _ => {
                if let Some(typed) = typed_text(press) {
                    self.insert(typed);
                }
            }
        }
        SettingsAction::Stay
    }

    /// What to do with the value typed for `row`.
    fn typed(&mut self, row: Row, input: &str) -> SettingsAction {
        let setting = match row {
            // The account row is never typed into.
            Row::ApiKey if input.is_empty() => return SettingsAction::Stay,
            Row::Account => return SettingsAction::Stay,
            Row::ApiKey => return SettingsAction::StoreKey(input.to_owned()),
            Row::Setting(setting) => setting,
        };
        let value = match (setting.kind, input.is_empty()) {
            (_, true) if setting.optional => None,
            (SettingKind::Number, _) => match input.replace(',', ".").parse::<f64>() {
                Ok(number) => Some(ConfigValue::Number(number)),
                Err(_) => {
                    self.failed(text::NOT_A_NUMBER.to_owned());
                    return SettingsAction::Stay;
                }
            },
            (_, true) => {
                self.failed(text::EMPTY.to_owned());
                return SettingsAction::Stay;
            }
            _ => Some(ConfigValue::Text(input.to_owned())),
        };
        SettingsAction::Save { key: setting.key, value }
    }

    /// The panel shown over the bottom rows: title, settings under the name
    /// of their section, and a hint.
    pub(super) fn lines(&self, config: &Config) -> Vec<PanelLine> {
        let rows = rows();
        let mut list = Vec::with_capacity(rows.len() + 8);
        let mut selected_line = 0;
        for (index, row) in rows.iter().enumerate() {
            if index == 0 || rows[index - 1].section() != row.section() {
                list.push(PanelLine::new(row.section(), PanelTone::Muted));
            }
            if index == self.selected {
                selected_line = list.len();
            }
            list.push(self.setting_line(*row, index == self.selected, config));
        }
        // Keep the highlighted row in the window of visible ones.
        let first = (selected_line + 1).saturating_sub(MAX_VISIBLE);
        let mut lines = vec![PanelLine::new(text::TITLE, PanelTone::Muted)];
        lines.extend(list.into_iter().skip(first).take(MAX_VISIBLE));
        lines.push(self.footer(rows.get(self.selected).copied()));
        lines
    }

    fn setting_line(&self, row: Row, selected: bool, config: &Config) -> PanelLine {
        let value = match (&self.editing, selected) {
            (Some(input), true) => typed_value(row, input),
            _ => self.value(row, config),
        };
        let label = row.label();
        let text = format!("{INDENT}{label:<LABEL_WIDTH$}{value}");
        PanelLine { text, selected, tone: PanelTone::Normal }
    }

    fn value(&self, row: Row, config: &Config) -> String {
        match row {
            Row::ApiKey => text::key_status(config.ai_provider, self.key_stored).to_owned(),
            Row::Account => self.account.clone().unwrap_or_else(|| text::NO_ACCOUNT.to_owned()),
            Row::Setting(setting) => match config.value_of(setting.key) {
                Some(ConfigValue::Text(hidden)) if setting.key == "prompt.hide_modules" => {
                    if hidden.is_empty() {
                        text::NO_MODULES.to_owned()
                    } else {
                        hidden
                    }
                }
                value => value.map(|value| text::shown(&value)).unwrap_or_default(),
            },
        }
    }

    /// The last line: how the last change went, or how to change this row.
    fn footer(&self, row: Option<Row>) -> PanelLine {
        if let Some((message, tone)) = &self.status {
            return PanelLine::new(message.clone(), *tone);
        }
        let hint = match (row, self.editing.is_some()) {
            (Some(Row::ApiKey), true) => text::KEY_HINT,
            (Some(Row::Setting(setting)), true) if setting.optional => text::OPTIONAL_HINT,
            (_, true) => text::EDIT_HINT,
            (Some(Row::Setting(setting)), _) if setting.key == "prompt.hide_modules" => {
                text::MODULES_HINT
            }
            (Some(Row::Setting(setting)), false) if setting.key.starts_with("theme.") => {
                text::THEME_HINT
            }
            (Some(Row::Account), false) if self.account.is_some() => text::ACCOUNT_HINT,
            _ => "",
        };
        PanelLine::new(hint, PanelTone::Muted)
    }
}

/// What is being typed, with a cursor; a key is never shown.
fn typed_value(row: Row, input: &str) -> String {
    match row {
        Row::ApiKey | Row::Account => format!("{}▏", "•".repeat(input.chars().count())),
        Row::Setting(_) => format!("{input}▏"),
    }
}

#[cfg(test)]
#[path = "settings_panel_tests.rs"]
mod tests;
