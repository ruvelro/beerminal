//! Keyboard shortcuts handled by the application instead of the program.

use super::key::{Key, KeyPress};

/// An action of the application itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCommand {
    Copy,
    Paste,
    CloseWindow,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

/// Returns the application command bound to `press`, if any.
///
/// All shortcuts use Command alone, so they never collide with what
/// terminal programs can receive.
#[must_use]
pub fn app_command(press: &KeyPress) -> Option<AppCommand> {
    let modifiers = press.modifiers;
    if !modifiers.command || modifiers.control || modifiers.alt {
        return None;
    }
    let Key::Char(ch) = press.key else {
        return None;
    };
    match ch.to_ascii_lowercase() {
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
    use crate::keys::{Modifiers, NamedKey};

    const COMMAND: Modifiers = Modifiers {
        command: true,
        ..Modifiers::NONE
    };

    fn press(key: Key, modifiers: Modifiers) -> KeyPress {
        KeyPress {
            key,
            modifiers,
            text: None,
        }
    }

    #[test]
    fn command_letters_map_to_commands() {
        assert_eq!(
            app_command(&press(Key::Char('c'), COMMAND)),
            Some(AppCommand::Copy)
        );
        assert_eq!(
            app_command(&press(Key::Char('V'), COMMAND)),
            Some(AppCommand::Paste)
        );
        assert_eq!(
            app_command(&press(Key::Char('+'), COMMAND)),
            Some(AppCommand::ZoomIn)
        );
        assert_eq!(app_command(&press(Key::Char('x'), COMMAND)), None);
    }

    #[test]
    fn other_modifier_combinations_are_left_alone() {
        assert_eq!(app_command(&press(Key::Char('c'), Modifiers::NONE)), None);
        let control_command = Modifiers {
            control: true,
            ..COMMAND
        };
        assert_eq!(app_command(&press(Key::Char('c'), control_command)), None);
        assert_eq!(
            app_command(&press(Key::Named(NamedKey::Enter), COMMAND)),
            None
        );
    }
}
