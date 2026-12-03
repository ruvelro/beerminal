//! The settings panel in the window: opening it and carrying out its changes.

use beerminal_core::config::ConfigValue;
use beerminal_core::keys::KeyPress;

use super::running::Running;
use super::settings_panel::{SettingsAction, SettingsPanel};
use super::settings_text as text;
use crate::error::UiError;

impl Running {
    /// Opens the settings panel, or closes it if it is open.
    pub(super) fn toggle_settings(&mut self) {
        self.settings_panel = match self.settings_panel {
            Some(_) => None,
            None => {
                self.palette = None;
                Some(SettingsPanel::new(self.key_stored()))
            }
        };
        self.request_redraw();
    }

    /// Whether the Keychain has a key for the configured provider.
    fn key_stored(&self) -> bool {
        let account = self.settings.config.ai_provider.key_account();
        account.is_some_and(|account| self.secrets.secret(account).is_some())
    }

    /// Lets the settings panel handle a key. Returns `false` when it is not
    /// open or the key is an application shortcut (paste, close…).
    pub(super) fn settings_key(&mut self, press: &KeyPress) -> Result<bool, UiError> {
        let Some(panel) = &mut self.settings_panel else {
            return Ok(false);
        };
        if press.modifiers.command {
            return Ok(false);
        }
        match panel.key(press, &self.settings.config) {
            SettingsAction::Stay => {}
            SettingsAction::Close => self.settings_panel = None,
            SettingsAction::Save { key, value } => self.save_setting(key, value)?,
            SettingsAction::StoreKey(secret) => self.store_key(&secret),
        }
        self.request_redraw();
        Ok(true)
    }

    /// Adds composed or pasted text to the value being typed. Returns
    /// `false` when the panel is not open.
    pub(super) fn settings_text(&mut self, typed: &str) -> bool {
        let Some(panel) = &mut self.settings_panel else {
            return false;
        };
        panel.insert(typed);
        self.request_redraw();
        true
    }

    /// Validates the value, writes it to the configuration file and applies it.
    fn save_setting(&mut self, key: &str, value: Option<ConfigValue>) -> Result<(), UiError> {
        let checked = match &value {
            Some(value) => self.settings.config.clone().apply(key, value),
            None => Ok(()),
        };
        let saved = match checked {
            Err(error) => Err(text::invalid_value(&error)),
            Ok(()) => self
                .settings_source
                .save(key, value.as_ref())
                .map_err(|reason| text::save_failed(&reason)),
        };
        if saved.is_ok() {
            self.reload_settings()?;
        }
        let key_stored = self.key_stored();
        if let Some(panel) = &mut self.settings_panel {
            panel.key_stored = key_stored;
            match saved {
                Ok(()) => panel.succeeded(text::SAVED),
                Err(message) => panel.failed(message),
            }
        }
        Ok(())
    }

    /// Stores the API key of the configured provider in the Keychain.
    fn store_key(&mut self, secret: &str) {
        let Some(account) = self.settings.config.ai_provider.key_account() else {
            return;
        };
        let stored = self.secrets.store(account, secret);
        if let Some(panel) = &mut self.settings_panel {
            match stored {
                Ok(()) => {
                    panel.key_stored = true;
                    panel.succeeded(text::KEY_SAVED);
                }
                Err(reason) => panel.failed(text::save_failed(&reason)),
            }
        }
    }
}
