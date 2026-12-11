//! Keyboard shortcuts handled by the application instead of the program.

use super::key::{Key, KeyPress, NamedKey};

/// An action of the application itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCommand {
    Copy,
    Paste,
    CloseWindow,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    NewTab,
    /// Search the output of the terminal.
    Find,
    /// Open the command palette.
    Palette,
    /// Open the settings panel.
    Settings,
    NextTab,
    PreviousTab,
    /// Open another terminal to the right of this one, in the same tab.
    SplitRight,
    /// Open another terminal below this one, in the same tab.
    SplitDown,
    /// Move the keyboard to the next terminal of the tab.
    NextPane,
    PreviousPane,
    /// Switch to the tab with this number, counting from 1.
    SelectTab(u8),
    /// Ask the language model about the last failed command.
    Diagnose,
    /// Undo the last file change applied from a diagnosis.
    UndoPatch,
}

/// Returns the application command bound to `press`, if any.
///
/// All shortcuts use Command alone, so they never collide with what
/// terminal programs can receive.
#[must_use]
pub fn app_command(press: &KeyPress) -> Option<AppCommand> {
    let modifiers = press.modifiers;
    // Control+Tab cycles through tabs, as in browsers.
    if press.key == Key::Named(NamedKey::Tab)
        && modifiers.control
        && !modifiers.command
        && !modifiers.alt
    {
        return Some(if modifiers.shift { AppCommand::PreviousTab } else { AppCommand::NextTab });
    }
    if !modifiers.command || modifiers.control {
        return None;
    }
    let Key::Char(ch) = press.key else {
        return None;
    };
    if modifiers.alt {
        return ch.eq_ignore_ascii_case(&'z').then_some(AppCommand::UndoPatch);
    }
    match ch.to_ascii_lowercase() {
        'i' => Some(AppCommand::Diagnose),
        't' => Some(AppCommand::NewTab),
        'f' => Some(AppCommand::Find),
        'p' => Some(AppCommand::Palette),
        ',' => Some(AppCommand::Settings),
        '}' | ']' if modifiers.shift => Some(AppCommand::NextTab),
        '{' | '[' if modifiers.shift => Some(AppCommand::PreviousTab),
        ']' => Some(AppCommand::NextPane),
        '[' => Some(AppCommand::PreviousPane),
        'd' if modifiers.shift => Some(AppCommand::SplitDown),
        'd' => Some(AppCommand::SplitRight),
        digit @ '1'..='9' => Some(AppCommand::SelectTab(digit as u8 - b'0')),
        'c' => Some(AppCommand::Copy),
        'v' => Some(AppCommand::Paste),
        'w' => Some(AppCommand::CloseWindow),
        '=' | '+' => Some(AppCommand::ZoomIn),
        '-' => Some(AppCommand::ZoomOut),
        '0' => Some(AppCommand::ZoomReset),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Modifiers;

    const COMMAND: Modifiers = Modifiers { command: true, ..Modifiers::NONE };

    fn press(key: Key, modifiers: Modifiers) -> KeyPress {
        KeyPress { key, modifiers, text: None }
    }

    #[test]
    fn command_letters_map_to_commands() {
        assert_eq!(app_command(&press(Key::Char('c'), COMMAND)), Some(AppCommand::Copy));
        assert_eq!(app_command(&press(Key::Char('V'), COMMAND)), Some(AppCommand::Paste));
        assert_eq!(app_command(&press(Key::Char('+'), COMMAND)), Some(AppCommand::ZoomIn));
        assert_eq!(app_command(&press(Key::Char('x'), COMMAND)), None);
    }

    #[test]
    fn tab_shortcuts() {
        assert_eq!(app_command(&press(Key::Char('t'), COMMAND)), Some(AppCommand::NewTab));
        assert_eq!(app_command(&press(Key::Char('f'), COMMAND)), Some(AppCommand::Find));
        assert_eq!(app_command(&press(Key::Char('P'), COMMAND)), Some(AppCommand::Palette));
        assert_eq!(app_command(&press(Key::Char('3'), COMMAND)), Some(AppCommand::SelectTab(3)));
        let control = Modifiers { control: true, ..Modifiers::NONE };
        let tab = Key::Named(NamedKey::Tab);
        assert_eq!(app_command(&press(tab, control)), Some(AppCommand::NextTab));
        let back = Modifiers { shift: true, ..control };
        assert_eq!(app_command(&press(tab, back)), Some(AppCommand::PreviousTab));
        assert_eq!(app_command(&press(tab, Modifiers::NONE)), None);
    }

    #[test]
    fn pane_shortcuts() {
        let shifted = Modifiers { shift: true, ..COMMAND };
        assert_eq!(app_command(&press(Key::Char('d'), COMMAND)), Some(AppCommand::SplitRight));
        assert_eq!(app_command(&press(Key::Char('D'), shifted)), Some(AppCommand::SplitDown));
        assert_eq!(app_command(&press(Key::Char(']'), COMMAND)), Some(AppCommand::NextPane));
        assert_eq!(app_command(&press(Key::Char('['), COMMAND)), Some(AppCommand::PreviousPane));
        assert_eq!(app_command(&press(Key::Char('}'), shifted)), Some(AppCommand::NextTab));
    }

    #[test]
    fn diagnosis_shortcuts() {
        assert_eq!(app_command(&press(Key::Char('i'), COMMAND)), Some(AppCommand::Diagnose));
        let option_command = Modifiers { alt: true, ..COMMAND };
        assert_eq!(
            app_command(&press(Key::Char('z'), option_command)),
            Some(AppCommand::UndoPatch)
        );
        assert_eq!(app_command(&press(Key::Char('c'), option_command)), None);
    }

    #[test]
    fn other_modifier_combinations_are_left_alone() {
        assert_eq!(app_command(&press(Key::Char('c'), Modifiers::NONE)), None);
        let control_command = Modifiers { control: true, ..COMMAND };
        assert_eq!(app_command(&press(Key::Char('c'), control_command)), None);
        assert_eq!(app_command(&press(Key::Named(NamedKey::Enter), COMMAND)), None);
    }
}
