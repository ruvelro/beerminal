//! Mouse input as terminal programs expect it.

mod encode;
mod event;

pub use encode::{encode_mouse, wheel_as_arrows};
pub use event::{MouseAction, MouseButton};
