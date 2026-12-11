//! The user's own keyboard shortcuts, over the built-in ones.

use super::key::{Key, KeyPress, Modifiers, NamedKey};
use super::shortcut::{app_command, AppCommand};

/// The actions that can be given another shortcut: the name each has in
/// the configuration, and its built-in shortcut as it is shown.
const ACTIONS: [(&str, AppCommand, &str); 18] = [
    ("copy", AppCommand::Copy, "⌘C"),
    ("paste", AppCommand::Paste, "⌘V"),
    ("close", AppCommand::CloseWindow, "⌘W"),
    ("zoom_in", AppCommand::ZoomIn, "⌘+"),
    ("zoom_out", AppCommand::ZoomOut, "⌘-"),
    ("zoom_reset", AppCommand::ZoomReset, "⌘0"),
    ("new_tab", AppCommand::NewTab, "⌘T"),
    ("next_tab", AppCommand::NextTab, "⌃Tab"),
    ("previous_tab", AppCommand::PreviousTab, "⌃⇧Tab"),
    ("split_right", AppCommand::SplitRight, "⌘D"),
    ("split_down", AppCommand::SplitDown, "⇧⌘D"),
    ("next_pane", AppCommand::NextPane, "⌘]"),
    ("previous_pane", AppCommand::PreviousPane, "⌘["),
    ("find", AppCommand::Find, "⌘F"),
    ("palette", AppCommand::Palette, "⌘P"),
    ("settings", AppCommand::Settings, "⌘,"),
    ("diagnose", AppCommand::Diagnose, "⌘I"),
    ("undo_patch", AppCommand::UndoPatch, "⌥⌘Z"),
];

/// A key with the modifiers held for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    modifiers: Modifiers,
    key: Key,
}

impl Chord {
    /// Reads `cmd+shift+d`: modifiers (`cmd`, `ctrl`, `alt` or `opt`,
    /// `shift`) and then a character or the name of a key. Command is
    /// required, so that nothing a program can receive is taken from it.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = Modifiers::NONE;
        let mut key = None;
        // `cmd++` is Command and the plus key.
        let text = text.trim().to_lowercase();
        let (text, plus) = match text.strip_suffix("++") {
            Some(rest) => (rest.to_owned(), true),
            None => (text, false),
        };
        for part in text.split('+').map(str::trim).filter(|part| !part.is_empty()) {
            match part {
                "cmd" | "command" | "⌘" => modifiers.command = true,
                "ctrl" | "control" | "⌃" => modifiers.control = true,
                "alt" | "opt" | "option" | "⌥" => modifiers.alt = true,
                "shift" | "⇧" => modifiers.shift = true,
                name if key.is_none() => key = Some(key_named(name)?),
                _ => return None,
            }
        }
        let key = if plus { Key::Char('+') } else { key? };
        modifiers.command.then_some(Self { modifiers, key })
    }

    fn matches(&self, press: &KeyPress) -> bool {
        let same_key = match (self.key, press.key) {
            (Key::Char(wanted), Key::Char(pressed)) => {
                pressed.to_lowercase().eq(wanted.to_lowercase())
            }
            (wanted, pressed) => wanted == pressed,
        };
        same_key && self.modifiers == press.modifiers
    }

    /// As macOS writes shortcuts: `⇧⌘D`.
    #[must_use]
    pub fn label(&self) -> String {
        let mut label = String::new();
        let marks = [
            (self.modifiers.control, '⌃'),
            (self.modifiers.alt, '⌥'),
            (self.modifiers.shift, '⇧'),
            (self.modifiers.command, '⌘'),
        ];
        label.extend(marks.into_iter().filter(|(held, _)| *held).map(|(_, mark)| mark));
        match self.key {
            Key::Char(ch) => label.extend(ch.to_uppercase()),
            Key::Named(NamedKey::Function(number)) => label.push_str(&format!("F{number}")),
            Key::Named(named) => {
                let name =
                    KEY_NAMES.iter().find(|(_, key, _)| *key == named).map(|(_, _, shown)| *shown);
                label.push_str(name.unwrap_or("?"));
            }
        }
        label
    }
}

/// Keys with a name: how it is written in the configuration and how shown.
const KEY_NAMES: [(&str, NamedKey, &str); 13] = [
    ("enter", NamedKey::Enter, "↩"),
    ("tab", NamedKey::Tab, "Tab"),
    ("backspace", NamedKey::Backspace, "⌫"),
    ("escape", NamedKey::Escape, "Esc"),
    ("up", NamedKey::Up, "↑"),
    ("down", NamedKey::Down, "↓"),
    ("left", NamedKey::Left, "←"),
    ("right", NamedKey::Right, "→"),
    ("home", NamedKey::Home, "Inicio"),
    ("end", NamedKey::End, "Fin"),
    ("pageup", NamedKey::PageUp, "RePág"),
    ("pagedown", NamedKey::PageDown, "AvPág"),
    ("delete", NamedKey::Delete, "⌦"),
];

fn key_named(name: &str) -> Option<Key> {
    if let Some((_, key, _)) = KEY_NAMES.iter().find(|(known, _, _)| *known == name) {
        return Some(Key::Named(*key));
    }
    if name == "space" {
        return Some(Key::Char(' '));
    }
    if let Some(number) = name.strip_prefix('f').and_then(|number| number.parse::<u8>().ok()) {
        return (1..=12).contains(&number).then_some(Key::Named(NamedKey::Function(number)));
    }
    let mut chars = name.chars();
    let single = chars.next().filter(|_| chars.next().is_none())?;
    (!single.is_control()).then_some(Key::Char(single))
}

/// Why a shortcut of the configuration cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingError {
    UnknownAction,
    BadChord,
}

/// Which action each shortcut runs: the built-in ones, except for the
/// actions the user gave another shortcut or none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shortcuts {
    /// The actions with a shortcut of the user's; `None` leaves one without.
    custom: Vec<(AppCommand, Option<Chord>)>,
}

impl Shortcuts {
    /// Gives the action called `action` the shortcut written in `chord`
    /// instead of its built-in one; an empty `chord` leaves it without.
    pub fn bind(&mut self, action: &str, chord: &str) -> Result<(), BindingError> {
        let (_, command, _) = ACTIONS
            .iter()
            .find(|(name, _, _)| *name == action)
            .ok_or(BindingError::UnknownAction)?;
        let chord = match chord.trim() {
            "" | "none" => None,
            written => Some(Chord::parse(written).ok_or(BindingError::BadChord)?),
        };
        self.custom.retain(|(bound, _)| bound != command);
        self.custom.push((*command, chord));
        Ok(())
    }

    /// The action `press` runs, if it is a shortcut.
    #[must_use]
    pub fn command(&self, press: &KeyPress) -> Option<AppCommand> {
        let chosen = |(command, chord): &(AppCommand, Option<Chord>)| {
            chord.filter(|chord| chord.matches(press)).map(|_| *command)
        };
        if let Some(command) = self.custom.iter().rev().find_map(chosen) {
            return Some(command);
        }
        // An action with a shortcut of the user's no longer answers to its own.
        app_command(press).filter(|command| !self.custom.iter().any(|(bound, _)| bound == command))
    }

    /// The shortcut of `command` as it is shown; `None` if it has none.
    #[must_use]
    pub fn label(&self, command: AppCommand) -> Option<String> {
        if let Some((_, chord)) = self.custom.iter().find(|(bound, _)| *bound == command) {
            return chord.map(|chord| chord.label());
        }
        ACTIONS
            .iter()
            .find(|(_, known, _)| *known == command)
            .map(|(_, _, label)| (*label).to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: Modifiers) -> KeyPress {
        KeyPress { key, modifiers, text: None }
    }

    const COMMAND: Modifiers = Modifiers { command: true, ..Modifiers::NONE };
    const SHIFT_COMMAND: Modifiers = Modifiers { shift: true, ..COMMAND };

    #[test]
    fn chords_are_read_and_shown() {
        let label = |text| Chord::parse(text).map(|chord| chord.label());
        assert_eq!(label("cmd+shift+d").as_deref(), Some("⇧⌘D"));
        assert_eq!(label(" Ctrl + Opt + CMD + left ").as_deref(), Some("⌃⌥⌘←"));
        assert_eq!(label("cmd++").as_deref(), Some("⌘+"));
        assert_eq!(label("cmd+f5").as_deref(), Some("⌘F5"));
        assert_eq!(label("cmd+space").as_deref(), Some("⌘ "));
        // Without Command it could take a key from the programs.
        assert_eq!(label("ctrl+c"), None);
        assert_eq!(label("cmd"), None);
        assert_eq!(label("cmd+a+b"), None);
        assert_eq!(label("cmd+nosuchkey"), None);
    }

    #[test]
    fn without_changes_the_built_in_shortcuts_apply() {
        let shortcuts = Shortcuts::default();
        assert_eq!(shortcuts.command(&press(Key::Char('t'), COMMAND)), Some(AppCommand::NewTab));
        assert_eq!(shortcuts.label(AppCommand::NewTab).as_deref(), Some("⌘T"));
        assert_eq!(shortcuts.label(AppCommand::SelectTab(2)), None);
    }

    #[test]
    fn an_action_moves_to_the_shortcut_the_user_gives_it() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.bind("new_tab", "cmd+shift+n").unwrap();
        assert_eq!(
            shortcuts.command(&press(Key::Char('N'), SHIFT_COMMAND)),
            Some(AppCommand::NewTab)
        );
        assert_eq!(shortcuts.command(&press(Key::Char('t'), COMMAND)), None, "its own is free");
        assert_eq!(shortcuts.label(AppCommand::NewTab).as_deref(), Some("⇧⌘N"));

        // Taking the shortcut of another action wins over it.
        shortcuts.bind("find", "cmd+p").unwrap();
        assert_eq!(shortcuts.command(&press(Key::Char('p'), COMMAND)), Some(AppCommand::Find));
        assert_eq!(shortcuts.command(&press(Key::Char('f'), COMMAND)), None);

        shortcuts.bind("find", "").unwrap();
        assert_eq!(shortcuts.command(&press(Key::Char('p'), COMMAND)), Some(AppCommand::Palette));
        assert_eq!(shortcuts.label(AppCommand::Find), None);
    }

    #[test]
    fn what_cannot_be_understood_is_refused() {
        let mut shortcuts = Shortcuts::default();
        assert_eq!(shortcuts.bind("fly", "cmd+x"), Err(BindingError::UnknownAction));
        assert_eq!(shortcuts.bind("copy", "x"), Err(BindingError::BadChord));
        assert_eq!(shortcuts, Shortcuts::default());
    }
}
