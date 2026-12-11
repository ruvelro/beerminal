//! Translation of key presses into the byte sequences terminal programs expect.

mod bindings;
mod encode;
mod key;
mod shortcut;

pub use bindings::{BindingError, Chord, Shortcuts};
pub use encode::encode_key;
pub use key::{Key, KeyPress, Modifiers, NamedKey};
pub use shortcut::{app_command, AppCommand};
