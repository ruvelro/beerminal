//! Maps winit mouse buttons to the core's model.

use beerminal_core::mouse::MouseButton;
use winit::event::MouseButton as WinitButton;

pub(crate) fn mouse_button(button: WinitButton) -> Option<MouseButton> {
    match button {
        WinitButton::Left => Some(MouseButton::Left),
        WinitButton::Middle => Some(MouseButton::Middle),
        WinitButton::Right => Some(MouseButton::Right),
        _ => None,
    }
}
