//! Searching the terminal's output (⌘F).

use beerminal_core::keys::{Key, KeyPress, NamedKey};
use beerminal_core::ports::{FindDirection, ScrollRequest};

use super::keyboard::typed_text;
use super::messages::find_bar_text;
use super::running::Running;

/// The search being typed in a tab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FindBar {
    query: String,
    /// Whether the last search found something.
    found: bool,
}

impl FindBar {
    /// What the bar shows over the last row.
    pub(super) fn text(&self) -> String {
        find_bar_text(&self.query, self.found || self.query.is_empty())
    }
}

impl Running {
    pub(super) fn open_find(&mut self) {
        self.tab.find = Some(FindBar::default());
        self.request_redraw();
    }

    /// Lets the search bar handle a key. Returns whether it consumed it.
    pub(super) fn find_key(&mut self, press: &KeyPress) -> bool {
        if self.tab.find.is_none() || press.modifiers.command {
            return false;
        }
        match press.key {
            Key::Named(NamedKey::Escape) => self.tab.find = None,
            Key::Named(NamedKey::Enter) if press.modifiers.shift => {
                self.find_again(FindDirection::Newer);
            }
            Key::Named(NamedKey::Enter) => self.find_again(FindDirection::Older),
            Key::Named(NamedKey::Backspace) => {
                self.edit_find(|query| {
                    query.pop();
                });
            }
            _ => {
                // Keys that type nothing neither search nor reach the program.
                if let Some(text) = typed_text(press) {
                    self.find_text(text);
                }
            }
        }
        self.request_redraw();
        true
    }

    /// Adds text to the search (typed, composed or pasted). Returns `false`
    /// when no search is open.
    pub(super) fn find_text(&mut self, text: &str) -> bool {
        if self.tab.find.is_none() {
            return false;
        }
        self.edit_find(|query| query.extend(text.chars().filter(|ch| !ch.is_control())));
        self.request_redraw();
        true
    }

    /// Changes the query and searches again from the end of the output.
    fn edit_find(&mut self, edit: impl FnOnce(&mut String)) {
        let Some(bar) = &mut self.tab.find else { return };
        edit(&mut bar.query);
        self.tab.session.clear_selection();
        self.tab.session.scroll(ScrollRequest::Bottom);
        self.find_again(FindDirection::Older);
    }

    fn find_again(&mut self, direction: FindDirection) {
        if let Some(bar) = &mut self.tab.find {
            bar.found = self.tab.session.find(&bar.query, direction);
        }
    }
}
