//! Keyboard handling: application shortcuts, notices and program input.

use beerminal_core::keys::{encode_key, AppCommand, Key, KeyPress, Modifiers, NamedKey};
use beerminal_core::ports::ScrollRequest;
use beerminal_core::screen::SplitDirection;
use winit::event::{ElementState, KeyEvent};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

use super::messages::CLIPBOARD_FAILED;
use super::notice::Notice;
use super::running::Running;
use crate::error::UiError;
use crate::input;

impl Running {
    /// Handles a key event. Returns `true` when the window should close.
    pub(crate) fn key(&mut self, event: &KeyEvent) -> Result<bool, UiError> {
        if event.state != ElementState::Pressed {
            return Ok(false);
        }
        let unmodified = event.key_without_modifiers();
        let Some(press) = input::key_press(
            &event.logical_key,
            &unmodified,
            event.text.as_deref(),
            self.modifiers,
        ) else {
            return Ok(false);
        };

        if self.tab.notice.is_some() && self.answer_notice(&press)? {
            return Ok(false);
        }
        if self.settings_key(&press)? {
            return Ok(false);
        }
        if let Some(close) = self.palette_key(&press)? {
            return Ok(close);
        }
        if self.find_key(&press) {
            return Ok(false);
        }
        if self.assistant_key(&press)? {
            return Ok(false);
        }
        if let Some(command) = self.settings.config.shortcuts.command(&press) {
            return self.run_command(command);
        }
        if let Some(request) = scrollback_shortcut(press.key, press.modifiers) {
            self.scroll(request);
            return Ok(false);
        }
        if self.editing_key(&press)? {
            return Ok(false);
        }
        if let Some(bytes) = encode_key(&press, self.tab.snapshot.modes) {
            self.send(bytes)?;
        }
        Ok(false)
    }

    pub(super) fn run_command(&mut self, command: AppCommand) -> Result<bool, UiError> {
        match command {
            AppCommand::Copy => self.copy_selection(),
            AppCommand::Paste => self.paste()?,
            AppCommand::CloseWindow => self.dismiss_active_tab()?,
            AppCommand::ZoomIn => self.zoom(Some(1))?,
            AppCommand::ZoomOut => self.zoom(Some(-1))?,
            AppCommand::ZoomReset => self.zoom(None)?,
            AppCommand::Diagnose => self.diagnose()?,
            AppCommand::UndoPatch => self.undo_patch()?,
            AppCommand::NewTab => self.new_tab()?,
            AppCommand::Find => self.open_find(),
            AppCommand::Palette => self.open_palette(),
            AppCommand::Settings => self.toggle_settings(),
            AppCommand::NextTab => self.cycle_tab(1)?,
            AppCommand::PreviousTab => self.cycle_tab(-1)?,
            AppCommand::SplitRight => self.split(SplitDirection::SideBySide)?,
            AppCommand::SplitDown => self.split(SplitDirection::Stacked)?,
            AppCommand::NextPane => self.cycle_pane(1)?,
            AppCommand::PreviousPane => self.cycle_pane(-1)?,
            AppCommand::SelectTab(number) => self.select_tab(usize::from(number) - 1)?,
        }
        Ok(false)
    }

    fn copy_selection(&mut self) {
        let Some(text) = self.tab.session.selection_text() else {
            return;
        };
        if self.clipboard.write_text(&text).is_err() {
            self.tab.notice = Some(Notice::info(CLIPBOARD_FAILED.to_owned()));
            self.request_redraw();
        }
    }
}

/// Shift+PageUp/PageDown browse the scrollback instead of reaching the program.
fn scrollback_shortcut(key: Key, modifiers: Modifiers) -> Option<ScrollRequest> {
    let shift_only = modifiers.shift && !modifiers.control && !modifiers.alt && !modifiers.command;
    match key {
        Key::Named(NamedKey::PageUp) if shift_only => Some(ScrollRequest::PageUp),
        Key::Named(NamedKey::PageDown) if shift_only => Some(ScrollRequest::PageDown),
        _ => None,
    }
}

/// The text `press` types, if it is ordinary typing rather than a shortcut.
pub(super) fn typed_text(press: &KeyPress) -> Option<&str> {
    let shortcut = press.modifiers.command || press.modifiers.control;
    press.text.as_deref().filter(|text| !shortcut && !text.chars().any(char::is_control))
}

/// Whether `press` is a plain Enter or Escape, the keys that answer a question.
pub(super) fn answer_key(press: &KeyPress) -> Option<bool> {
    match press.key {
        Key::Named(NamedKey::Enter) => Some(true),
        Key::Named(NamedKey::Escape) => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shift_page_keys_scroll_the_history() {
        let shift = Modifiers { shift: true, ..Modifiers::NONE };
        let page_up = Key::Named(NamedKey::PageUp);
        assert_eq!(scrollback_shortcut(page_up, shift), Some(ScrollRequest::PageUp));
        assert_eq!(scrollback_shortcut(page_up, Modifiers::NONE), None);
        assert_eq!(scrollback_shortcut(Key::Char('a'), shift), None);
    }

    #[test]
    fn enter_accepts_and_escape_rejects() {
        let press = |key| KeyPress { key, modifiers: Modifiers::NONE, text: None };
        assert_eq!(answer_key(&press(Key::Named(NamedKey::Enter))), Some(true));
        assert_eq!(answer_key(&press(Key::Named(NamedKey::Escape))), Some(false));
        assert_eq!(answer_key(&press(Key::Char('y'))), None);
    }
}
