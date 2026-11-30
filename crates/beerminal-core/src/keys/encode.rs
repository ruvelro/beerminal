//! xterm-compatible encoding of key presses.

use super::key::{Key, KeyPress, Modifiers, NamedKey};
use crate::screen::TerminalModes;

/// Returns the bytes to send to the terminal program for `press`.
///
/// `None` means the key is not meant for the program (for example, any
/// Command shortcut, which belongs to the application).
#[must_use]
pub fn encode_key(press: &KeyPress, modes: TerminalModes) -> Option<Vec<u8>> {
    if press.modifiers.command {
        return None;
    }
    match press.key {
        Key::Named(named) => Some(encode_named(named, press.modifiers, modes)),
        Key::Char(ch) => encode_char(ch, press),
    }
}

fn encode_char(ch: char, press: &KeyPress) -> Option<Vec<u8>> {
    if press.modifiers.control {
        if let Some(byte) = control_byte(ch) {
            return Some(vec![byte]);
        }
    }
    let text = press.text.as_deref().filter(|text| !text.is_empty())?;
    Some(text.as_bytes().to_vec())
}

/// The C0 control code produced by Control plus `ch`, if there is one.
fn control_byte(ch: char) -> Option<u8> {
    match ch.to_ascii_lowercase() {
        letter @ 'a'..='z' => Some(letter as u8 - b'a' + 1),
        '@' | ' ' | '2' => Some(0x00),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

fn encode_named(key: NamedKey, modifiers: Modifiers, modes: TerminalModes) -> Vec<u8> {
    match key {
        NamedKey::Enter => b"\r".to_vec(),
        NamedKey::Escape => b"\x1b".to_vec(),
        NamedKey::Tab if modifiers.shift => b"\x1b[Z".to_vec(),
        NamedKey::Tab => b"\t".to_vec(),
        NamedKey::Backspace => encode_backspace(modifiers),
        NamedKey::Left if is_alt_only(modifiers) => b"\x1bb".to_vec(),
        NamedKey::Right if is_alt_only(modifiers) => b"\x1bf".to_vec(),
        NamedKey::Up => cursor_sequence(b'A', modifiers, modes),
        NamedKey::Down => cursor_sequence(b'B', modifiers, modes),
        NamedKey::Right => cursor_sequence(b'C', modifiers, modes),
        NamedKey::Left => cursor_sequence(b'D', modifiers, modes),
        NamedKey::Home => cursor_sequence(b'H', modifiers, modes),
        NamedKey::End => cursor_sequence(b'F', modifiers, modes),
        NamedKey::Insert => tilde_sequence(2, modifiers),
        NamedKey::Delete => tilde_sequence(3, modifiers),
        NamedKey::PageUp => tilde_sequence(5, modifiers),
        NamedKey::PageDown => tilde_sequence(6, modifiers),
        NamedKey::Function(number) => function_sequence(number, modifiers),
    }
}

/// Option+arrow moves by word on macOS; shells expect Meta-b / Meta-f for that.
fn is_alt_only(modifiers: Modifiers) -> bool {
    modifiers.alt && !modifiers.shift && !modifiers.control
}

fn encode_backspace(modifiers: Modifiers) -> Vec<u8> {
    match (modifiers.alt, modifiers.control) {
        (true, _) => b"\x1b\x7f".to_vec(),
        (false, true) => b"\x08".to_vec(),
        (false, false) => b"\x7f".to_vec(),
    }
}

/// Arrows, Home and End: `CSI <final>`, `SS3 <final>` in application mode,
/// or `CSI 1 ; <mods> <final>` when modifiers are held.
fn cursor_sequence(final_byte: u8, modifiers: Modifiers, modes: TerminalModes) -> Vec<u8> {
    match modifiers.xterm_parameter() {
        Some(parameter) => format!("\x1b[1;{parameter}{}", final_byte as char).into_bytes(),
        None if modes.application_cursor => vec![0x1b, b'O', final_byte],
        None => vec![0x1b, b'[', final_byte],
    }
}

/// Editing keys: `CSI <code> ~` or `CSI <code> ; <mods> ~`.
fn tilde_sequence(code: u8, modifiers: Modifiers) -> Vec<u8> {
    match modifiers.xterm_parameter() {
        Some(parameter) => format!("\x1b[{code};{parameter}~").into_bytes(),
        None => format!("\x1b[{code}~").into_bytes(),
    }
}

fn function_sequence(number: u8, modifiers: Modifiers) -> Vec<u8> {
    const SS3_FINALS: [u8; 4] = *b"PQRS";
    const TILDE_CODES: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
    match number {
        1..=4 => {
            let final_byte = SS3_FINALS[usize::from(number - 1)];
            match modifiers.xterm_parameter() {
                Some(parameter) => format!("\x1b[1;{parameter}{}", final_byte as char).into_bytes(),
                None => vec![0x1b, b'O', final_byte],
            }
        }
        5..=12 => tilde_sequence(TILDE_CODES[usize::from(number - 5)], modifiers),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROL: Modifiers = Modifiers {
        control: true,
        ..Modifiers::NONE
    };
    const SHIFT: Modifiers = Modifiers {
        shift: true,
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

    fn named(key: NamedKey, modifiers: Modifiers) -> KeyPress {
        KeyPress {
            key: Key::Named(key),
            modifiers,
            text: None,
        }
    }

    fn typed(ch: char, modifiers: Modifiers, text: &str) -> KeyPress {
        KeyPress {
            key: Key::Char(ch),
            modifiers,
            text: Some(text.to_owned()),
        }
    }

    fn encode(press: &KeyPress) -> Option<Vec<u8>> {
        encode_key(press, TerminalModes::default())
    }

    #[test]
    fn plain_text_is_sent_as_utf8() {
        assert_eq!(
            encode(&typed('ñ', Modifiers::NONE, "ñ")),
            Some("ñ".as_bytes().to_vec())
        );
    }

    #[test]
    fn option_composed_text_is_sent_as_typed() {
        assert_eq!(encode(&typed('2', ALT, "@")), Some(b"@".to_vec()));
    }

    #[test]
    fn control_letters_become_c0_codes() {
        assert_eq!(encode(&typed('c', CONTROL, "")), Some(vec![0x03]));
        assert_eq!(encode(&typed('D', CONTROL, "")), Some(vec![0x04]));
        assert_eq!(encode(&typed('[', CONTROL, "")), Some(vec![0x1b]));
    }

    #[test]
    fn command_shortcuts_are_not_sent() {
        assert_eq!(encode(&typed('q', COMMAND, "q")), None);
        assert_eq!(encode(&named(NamedKey::Left, COMMAND)), None);
    }

    #[test]
    fn key_without_text_sends_nothing() {
        let press = KeyPress {
            key: Key::Char('a'),
            modifiers: Modifiers::NONE,
            text: None,
        };
        assert_eq!(encode(&press), None);
    }

    #[test]
    fn arrows_follow_cursor_mode() {
        let up = named(NamedKey::Up, Modifiers::NONE);
        assert_eq!(encode(&up), Some(b"\x1b[A".to_vec()));
        let application = TerminalModes {
            application_cursor: true,
            ..TerminalModes::default()
        };
        assert_eq!(encode_key(&up, application), Some(b"\x1bOA".to_vec()));
    }

    #[test]
    fn modified_arrows_use_xterm_parameters() {
        assert_eq!(
            encode(&named(NamedKey::Up, SHIFT)),
            Some(b"\x1b[1;2A".to_vec())
        );
        assert_eq!(
            encode(&named(NamedKey::Right, CONTROL)),
            Some(b"\x1b[1;5C".to_vec())
        );
    }

    #[test]
    fn option_arrows_move_by_word() {
        assert_eq!(encode(&named(NamedKey::Left, ALT)), Some(b"\x1bb".to_vec()));
        assert_eq!(
            encode(&named(NamedKey::Right, ALT)),
            Some(b"\x1bf".to_vec())
        );
    }

    #[test]
    fn editing_and_function_keys() {
        assert_eq!(
            encode(&named(NamedKey::Enter, Modifiers::NONE)),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode(&named(NamedKey::Backspace, Modifiers::NONE)),
            Some(vec![0x7f])
        );
        assert_eq!(
            encode(&named(NamedKey::Tab, SHIFT)),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(
            encode(&named(NamedKey::Delete, Modifiers::NONE)),
            Some(b"\x1b[3~".to_vec())
        );
        assert_eq!(
            encode(&named(NamedKey::PageUp, CONTROL)),
            Some(b"\x1b[5;5~".to_vec())
        );
        assert_eq!(
            encode(&named(NamedKey::Function(1), Modifiers::NONE)),
            Some(b"\x1bOP".to_vec())
        );
        assert_eq!(
            encode(&named(NamedKey::Function(5), Modifiers::NONE)),
            Some(b"\x1b[15~".to_vec())
        );
        assert_eq!(
            encode(&named(NamedKey::Function(12), SHIFT)),
            Some(b"\x1b[24;2~".to_vec())
        );
    }
}
