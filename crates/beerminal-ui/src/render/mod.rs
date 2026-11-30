//! Drawing of a screen snapshot.

mod fonts;
mod frame;
mod rects;
mod renderer;
mod rows;
mod spans;

pub(crate) use frame::{present_frame, Presented};
pub(crate) use renderer::TerminalRenderer;
