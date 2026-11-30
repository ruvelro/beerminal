//! Translation of windowing-system input into core types.

mod clicks;
mod keyboard;
mod mouse;

pub(crate) use clicks::ClickTracker;
pub(crate) use keyboard::{key_press, modifiers};
pub(crate) use mouse::mouse_button;
