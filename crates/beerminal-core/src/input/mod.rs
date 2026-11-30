//! The command-line editor shown at the prompt.

mod buffer;
mod command;
mod editor;
mod layout;
mod overlay;
mod words;

pub use buffer::LineBuffer;
pub use command::{editor_command, EditorCommand};
pub use editor::{EditorOutcome, LineEditor, ShellKey};
pub use layout::{layout_line, styled_line, EditorLayout, PlacedChar, StyledChar, TextStyle};
pub use overlay::overlay_editor;
