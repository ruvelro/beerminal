//! Maps winit keyboard events to the core's key model.

use beerminal_core::keys::{Key, KeyPress, Modifiers, NamedKey};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey as WinitNamed};

pub(crate) fn modifiers(state: ModifiersState) -> Modifiers {
    Modifiers {
        shift: state.shift_key(),
        control: state.control_key(),
        alt: state.alt_key(),
        command: state.super_key(),
    }
}

/// Builds a core key press.
///
/// `logical` is the key with the layout applied, `unmodified` the same key
/// ignoring modifiers, and `text` what the system composed for the press.
pub(crate) fn key_press(
    logical: &WinitKey,
    unmodified: &WinitKey,
    text: Option<&str>,
    modifiers: Modifiers,
) -> Option<KeyPress> {
    let key = match logical {
        WinitKey::Named(WinitNamed::Space) => Key::Char(' '),
        WinitKey::Named(named) => Key::Named(named_key(*named)?),
        WinitKey::Character(_) => Key::Char(base_char(unmodified).or_else(|| base_char(logical))?),
        WinitKey::Dead(_) | WinitKey::Unidentified(_) => return None,
    };
    let text = match key {
        Key::Char(' ') => Some(text.unwrap_or(" ").to_owned()),
        Key::Char(_) => text.map(str::to_owned),
        Key::Named(_) => None,
    };
    Some(KeyPress {
        key,
        modifiers,
        text,
    })
}

fn base_char(key: &WinitKey) -> Option<char> {
    match key {
        WinitKey::Character(text) => text.chars().next(),
        _ => None,
    }
}

fn named_key(named: WinitNamed) -> Option<NamedKey> {
    let key = match named {
        WinitNamed::Enter => NamedKey::Enter,
        WinitNamed::Tab => NamedKey::Tab,
        WinitNamed::Backspace => NamedKey::Backspace,
        WinitNamed::Escape => NamedKey::Escape,
        WinitNamed::ArrowUp => NamedKey::Up,
        WinitNamed::ArrowDown => NamedKey::Down,
        WinitNamed::ArrowLeft => NamedKey::Left,
        WinitNamed::ArrowRight => NamedKey::Right,
        WinitNamed::Home => NamedKey::Home,
        WinitNamed::End => NamedKey::End,
        WinitNamed::PageUp => NamedKey::PageUp,
        WinitNamed::PageDown => NamedKey::PageDown,
        WinitNamed::Insert => NamedKey::Insert,
        WinitNamed::Delete => NamedKey::Delete,
        WinitNamed::F1 => NamedKey::Function(1),
        WinitNamed::F2 => NamedKey::Function(2),
        WinitNamed::F3 => NamedKey::Function(3),
        WinitNamed::F4 => NamedKey::Function(4),
        WinitNamed::F5 => NamedKey::Function(5),
        WinitNamed::F6 => NamedKey::Function(6),
        WinitNamed::F7 => NamedKey::Function(7),
        WinitNamed::F8 => NamedKey::Function(8),
        WinitNamed::F9 => NamedKey::Function(9),
        WinitNamed::F10 => NamedKey::Function(10),
        WinitNamed::F11 => NamedKey::Function(11),
        WinitNamed::F12 => NamedKey::Function(12),
        _ => return None,
    };
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character(text: &str) -> WinitKey {
        WinitKey::Character(text.into())
    }

    #[test]
    fn character_keys_keep_their_base_and_text() {
        let alt = Modifiers {
            alt: true,
            ..Modifiers::NONE
        };
        let press = key_press(&character("@"), &character("2"), Some("@"), alt).unwrap();
        assert_eq!(press.key, Key::Char('2'));
        assert_eq!(press.text.as_deref(), Some("@"));
    }

    #[test]
    fn named_keys_carry_no_text() {
        let enter = WinitKey::Named(WinitNamed::Enter);
        let press = key_press(&enter, &enter, Some("\r"), Modifiers::NONE).unwrap();
        assert_eq!(press.key, Key::Named(NamedKey::Enter));
        assert_eq!(press.text, None);
    }

    #[test]
    fn space_is_a_character() {
        let space = WinitKey::Named(WinitNamed::Space);
        let press = key_press(&space, &space, None, Modifiers::NONE).unwrap();
        assert_eq!(press.key, Key::Char(' '));
        assert_eq!(press.text.as_deref(), Some(" "));
    }

    #[test]
    fn modifier_only_and_dead_keys_are_ignored() {
        let shift = WinitKey::Named(WinitNamed::Shift);
        assert_eq!(key_press(&shift, &shift, None, Modifiers::NONE), None);
        let dead = WinitKey::Dead(Some('´'));
        assert_eq!(key_press(&dead, &dead, None, Modifiers::NONE), None);
    }
}
