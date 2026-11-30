//! What a key press means to the line editor.

use crate::keys::{Key, KeyPress, NamedKey};

/// An editing action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorCommand {
    Insert(String),
    /// Add a line break without running the command.
    Newline,
    /// Run the command (or continue it on a new line if it is incomplete).
    Submit,
    DeleteBack,
    DeleteForward,
    /// Control+D: delete forward, or tell the shell "end of input" on an empty line.
    EndOfInput,
    DeleteWordBack,
    KillToLineStart,
    KillToLineEnd,
    /// Command+Backspace: delete the history entry being browsed, or the line start.
    RemoveEntryOrKill,
    Left,
    Right,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    Up,
    Down,
    Undo,
    Redo,
    Search,
    /// Control+C: discard the line.
    Cancel,
    /// Control+L: let the shell clear the screen.
    ClearScreen,
}

/// Maps a key press to an editing action. `None` means the editor has no use
/// for the key and it should be handed over to the shell's own line editor.
#[must_use]
pub fn editor_command(press: &KeyPress) -> Option<EditorCommand> {
    let modifiers = press.modifiers;
    match press.key {
        Key::Named(named) => named_command(named, press),
        Key::Char(ch) if modifiers.control && !modifiers.command && !modifiers.alt => {
            control_command(ch)
        }
        Key::Char(ch) if modifiers.command && !modifiers.control && !modifiers.alt => {
            match (ch.to_ascii_lowercase(), modifiers.shift) {
                ('z', false) => Some(EditorCommand::Undo),
                ('z', true) => Some(EditorCommand::Redo),
                _ => None,
            }
        }
        Key::Char(_) if modifiers.command || modifiers.control => None,
        Key::Char(_) => {
            let text = press.text.as_deref().filter(|text| !text.is_empty())?;
            Some(EditorCommand::Insert(text.to_owned()))
        }
    }
}

fn named_command(named: NamedKey, press: &KeyPress) -> Option<EditorCommand> {
    let modifiers = press.modifiers;
    let plain = !modifiers.control && !modifiers.alt && !modifiers.command;
    let command = match named {
        NamedKey::Enter if modifiers.shift || modifiers.alt => EditorCommand::Newline,
        NamedKey::Enter if plain => EditorCommand::Submit,
        NamedKey::Backspace if modifiers.command => EditorCommand::RemoveEntryOrKill,
        NamedKey::Backspace if modifiers.alt || modifiers.control => EditorCommand::DeleteWordBack,
        NamedKey::Backspace => EditorCommand::DeleteBack,
        NamedKey::Delete if plain => EditorCommand::DeleteForward,
        NamedKey::Left if modifiers.command => EditorCommand::LineStart,
        NamedKey::Right if modifiers.command => EditorCommand::LineEnd,
        NamedKey::Left if modifiers.alt || modifiers.control => EditorCommand::WordLeft,
        NamedKey::Right if modifiers.alt || modifiers.control => EditorCommand::WordRight,
        NamedKey::Left => EditorCommand::Left,
        NamedKey::Right => EditorCommand::Right,
        NamedKey::Home if plain => EditorCommand::LineStart,
        NamedKey::End if plain => EditorCommand::LineEnd,
        NamedKey::Up if plain => EditorCommand::Up,
        NamedKey::Down if plain => EditorCommand::Down,
        _ => return None,
    };
    Some(command)
}

fn control_command(ch: char) -> Option<EditorCommand> {
    let command = match ch.to_ascii_lowercase() {
        'a' => EditorCommand::LineStart,
        'e' => EditorCommand::LineEnd,
        'b' => EditorCommand::Left,
        'f' => EditorCommand::Right,
        'p' => EditorCommand::Up,
        'n' => EditorCommand::Down,
        'h' => EditorCommand::DeleteBack,
        'd' => EditorCommand::EndOfInput,
        'w' => EditorCommand::DeleteWordBack,
        'u' => EditorCommand::KillToLineStart,
        'k' => EditorCommand::KillToLineEnd,
        'j' | 'm' => EditorCommand::Submit,
        'r' => EditorCommand::Search,
        'c' => EditorCommand::Cancel,
        'l' => EditorCommand::ClearScreen,
        '_' | '-' => EditorCommand::Undo,
        _ => return None,
    };
    Some(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Modifiers;

    const CONTROL: Modifiers = Modifiers {
        control: true,
        ..Modifiers::NONE
    };
    const ALT: Modifiers = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    const COMMAND: Modifiers = Modifiers {
        command: true,
        ..Modifiers::NONE
    };
    const SHIFT: Modifiers = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };

    fn named(key: NamedKey, modifiers: Modifiers) -> Option<EditorCommand> {
        editor_command(&KeyPress {
            key: Key::Named(key),
            modifiers,
            text: None,
        })
    }

    fn typed(ch: char, modifiers: Modifiers, text: &str) -> Option<EditorCommand> {
        editor_command(&KeyPress {
            key: Key::Char(ch),
            modifiers,
            text: Some(text.to_owned()),
        })
    }

    #[test]
    fn text_including_option_composed_characters_is_inserted() {
        assert_eq!(
            typed('a', Modifiers::NONE, "a"),
            Some(EditorCommand::Insert("a".to_owned()))
        );
        assert_eq!(
            typed('2', ALT, "@"),
            Some(EditorCommand::Insert("@".to_owned()))
        );
        assert_eq!(typed('a', Modifiers::NONE, ""), None);
    }

    #[test]
    fn enter_variants() {
        assert_eq!(
            named(NamedKey::Enter, Modifiers::NONE),
            Some(EditorCommand::Submit)
        );
        assert_eq!(named(NamedKey::Enter, SHIFT), Some(EditorCommand::Newline));
    }

    #[test]
    fn mac_and_readline_shortcuts() {
        assert_eq!(named(NamedKey::Left, ALT), Some(EditorCommand::WordLeft));
        assert_eq!(
            named(NamedKey::Right, COMMAND),
            Some(EditorCommand::LineEnd)
        );
        assert_eq!(
            named(NamedKey::Backspace, ALT),
            Some(EditorCommand::DeleteWordBack)
        );
        assert_eq!(
            named(NamedKey::Backspace, COMMAND),
            Some(EditorCommand::RemoveEntryOrKill)
        );
        assert_eq!(typed('a', CONTROL, ""), Some(EditorCommand::LineStart));
        assert_eq!(typed('R', CONTROL, ""), Some(EditorCommand::Search));
        assert_eq!(typed('z', COMMAND, "z"), Some(EditorCommand::Undo));
        let redo = Modifiers {
            shift: true,
            ..COMMAND
        };
        assert_eq!(typed('Z', redo, "Z"), Some(EditorCommand::Redo));
    }

    #[test]
    fn keys_the_editor_does_not_know_are_left_to_the_shell() {
        assert_eq!(named(NamedKey::Tab, Modifiers::NONE), None);
        assert_eq!(named(NamedKey::Escape, Modifiers::NONE), None);
        assert_eq!(named(NamedKey::Function(2), Modifiers::NONE), None);
        assert_eq!(typed('x', CONTROL, ""), None);
        assert_eq!(typed('k', COMMAND, "k"), None);
    }
}
