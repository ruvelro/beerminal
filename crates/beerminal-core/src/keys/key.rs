//! Windowing-system independent description of a key press.

/// Keys that do not produce text by themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedKey {
    Enter,
    Tab,
    Backspace,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    /// Function key, `1..=12`.
    Function(u8),
}

/// The key that was pressed, ignoring modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Named(NamedKey),
    /// A character key, identified by its unmodified character.
    Char(char),
}

/// Modifier keys held during a key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub command: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        shift: false,
        control: false,
        alt: false,
        command: false,
    };

    /// xterm's modifier parameter (`1 + shift + 2*alt + 4*control`), if any is held.
    #[must_use]
    pub fn xterm_parameter(self) -> Option<u8> {
        let bits = u8::from(self.shift) | u8::from(self.alt) << 1 | u8::from(self.control) << 2;
        (bits != 0).then_some(bits + 1)
    }
}

/// A key press together with the text the operating system composed for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPress {
    pub key: Key,
    pub modifiers: Modifiers,
    /// Text produced by the keyboard layout (e.g. Option+2 gives `@` on a Spanish layout).
    pub text: Option<String>,
}
