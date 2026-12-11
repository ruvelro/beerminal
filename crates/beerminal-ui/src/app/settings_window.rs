//! The settings panel in the window: opening it and carrying out its changes.

use std::path::Path;

use beerminal_core::config::{AiProviderKind, ConfigValue};
use beerminal_core::keys::KeyPress;
use beerminal_core::ports::AiError;
use beerminal_core::theme::Appearance;

use super::notice::Notice;
use super::running::Running;
use super::settings_panel::{SettingsAction, SettingsPanel};
use super::settings_text as text;
use super::AppEvent;
use crate::error::UiError;

/// What is stored for signing in to a provider, as last looked up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Credentials {
    provider: AiProviderKind,
    /// Whether the Keychain has an API key for it.
    key_stored: bool,
    /// What the account row says; `None` if the provider has no sign-in.
    account: Option<String>,
}

impl Running {
    /// Opens the settings panel, or closes it if it is open.
    pub(super) fn toggle_settings(&mut self) {
        self.settings_panel = match self.settings_panel {
            Some(_) => None,
            None => {
                self.palette = None;
                // Shown at once with what was last known; the rows are
                // brought up to date when the lookup answers.
                let provider = self.settings.config.ai_provider;
                let known = self.credentials.clone().filter(|known| known.provider == provider);
                let (key_stored, account) =
                    known.map_or((false, None), |known| (known.key_stored, known.account));
                self.refresh_account_rows();
                Some(SettingsPanel::new(key_stored, account))
            }
        };
        self.request_redraw();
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
            SettingsAction::StoreKey(secret) => self.store_key(secret),
            SettingsAction::SignIn => self.start_account_change(true),
            SettingsAction::SignOut => self.start_account_change(false),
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

    /// A file was dropped on the window: a color scheme becomes the theme
    /// in use, kept in the user's folder of themes; of anything else, the
    /// path is typed.
    pub(crate) fn file_dropped(&mut self, file: &Path) -> Result<(), UiError> {
        if !self.settings_source.may_be_theme(file) {
            return self.type_path(file);
        }
        let notice = match self.settings_source.import_theme(file) {
            Ok(name) => {
                // With a theme per appearance, it replaces the one being shown.
                let key = match (self.settings.config.follow_system_appearance, self.appearance) {
                    (false, _) => "theme.name",
                    (true, Appearance::Dark) => "theme.dark",
                    (true, Appearance::Light) => "theme.light",
                };
                let value = ConfigValue::Text(name.as_str().to_owned());
                match self.settings_source.save(key, Some(&value)) {
                    Ok(()) => {
                        self.reload_settings()?;
                        text::theme_imported(name.as_str())
                    }
                    Err(reason) => text::save_failed(&reason),
                }
            }
            Err(reason) => text::theme_refused(&reason),
        };
        self.tab.notice = Some(Notice::info(notice));
        self.request_redraw();
        Ok(())
    }

    /// Types the path of `file`, quoted for the shell, where the cursor is.
    fn type_path(&mut self, file: &Path) -> Result<(), UiError> {
        let Some(path) = file.to_str().filter(|path| !path.contains(['\n', '\r'])) else {
            return Ok(());
        };
        let quoted = format!("'{}' ", path.replace('\'', "'\\''"));
        if !self.paste_into_editor(&quoted) {
            self.send_paste(&quoted)?;
        }
        Ok(())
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
        self.refresh_account_rows();
        if let Some(panel) = &mut self.settings_panel {
            match saved {
                Ok(()) => panel.succeeded(text::SAVED),
                Err(message) => panel.failed(message),
            }
        }
        Ok(())
    }

    /// Stores the API key of the configured provider in the Keychain, on a
    /// background thread: macOS may ask the user for permission first, and
    /// the window must keep drawing meanwhile.
    fn store_key(&mut self, secret: String) {
        let Some(account) = self.settings.config.ai_provider.key_account() else {
            return;
        };
        if let Some(panel) = &mut self.settings_panel {
            panel.working(text::SAVING_KEY);
        }
        let secrets = std::sync::Arc::clone(&self.secrets);
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("keychain".to_owned()).spawn(move || {
            let _ = proxy.send_event(AppEvent::KeyStored(secrets.store(account, &secret)));
        });
        if let Err(error) = spawned {
            self.key_stored_finished(Err(error.to_string()));
        }
    }

    /// Shows whether the Keychain kept the key.
    pub(super) fn key_stored_finished(&mut self, result: Result<(), String>) {
        self.refresh_account_rows();
        let message = match &result {
            Ok(()) => text::KEY_SAVED.to_owned(),
            Err(reason) => text::save_failed(reason),
        };
        match &mut self.settings_panel {
            Some(panel) => match result {
                Ok(()) => panel.succeeded(&message),
                Err(_) => panel.failed(message),
            },
            None => self.tab.notice = Some(Notice::info(message)),
        }
        self.request_redraw();
    }

    /// Brings the key and account rows up to date with the stored
    /// credentials. Asking the Keychain runs a helper program and macOS may
    /// stop to ask for permission, so it is done on another thread and the
    /// answer arrives as an event.
    fn refresh_account_rows(&mut self) {
        let provider = self.settings.config.ai_provider;
        let secrets = std::sync::Arc::clone(&self.secrets);
        let accounts = std::sync::Arc::clone(&self.ai_accounts);
        let proxy = self.proxy.clone();
        // If the thread cannot start, the rows keep what they said.
        let _ = std::thread::Builder::new().name("credentials".to_owned()).spawn(move || {
            let key_stored =
                provider.key_account().is_some_and(|account| secrets.secret(account).is_some());
            let account = accounts.status(provider);
            let found = Credentials { provider, key_stored, account };
            let _ = proxy.send_event(AppEvent::Credentials(found));
        });
    }

    /// The lookup of credentials answered. An answer about a provider that
    /// is no longer the configured one is of no use.
    pub(super) fn credentials_checked(&mut self, found: Credentials) {
        if found.provider != self.settings.config.ai_provider {
            return;
        }
        if let Some(panel) = &mut self.settings_panel {
            panel.key_stored = found.key_stored;
            panel.account.clone_from(&found.account);
            self.request_redraw();
        }
        self.credentials = Some(found);
    }

    /// Signs in to (or out of) the configured provider's account on a
    /// background thread: it waits for the user in the browser.
    fn start_account_change(&mut self, sign_in: bool) {
        let Some(panel) = &mut self.settings_panel else { return };
        if self.signing_in {
            panel.failed(text::ALREADY_SIGNING_IN.to_owned());
            return;
        }
        panel.working(if sign_in { text::SIGNING_IN } else { text::SIGNING_OUT });
        self.signing_in = true;
        let accounts = std::sync::Arc::clone(&self.ai_accounts);
        let provider = self.settings.config.ai_provider;
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("ai-sign-in".to_owned()).spawn(move || {
            let result =
                if sign_in { accounts.sign_in(provider) } else { accounts.sign_out(provider) };
            let _ = proxy.send_event(AppEvent::Account(result));
        });
        if let Err(error) = spawned {
            self.account_finished(Err(AiError::NotConfigured(error.to_string())));
        }
    }

    /// Shows how the sign-in went, in the panel or, if it was closed, as a notice.
    pub(super) fn account_finished(&mut self, result: Result<String, AiError>) {
        self.signing_in = false;
        self.refresh_account_rows();
        let message = match &result {
            Ok(message) => message.clone(),
            Err(error) => format!("No se pudo: {error}"),
        };
        match &mut self.settings_panel {
            Some(panel) => match result {
                Ok(_) => panel.succeeded(&message),
                Err(_) => panel.failed(message),
            },
            None => self.tab.notice = Some(Notice::info(message)),
        }
        self.request_redraw();
    }
}
