//! Windowing-system independent mouse events.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

/// Something the mouse did over the terminal grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press(MouseButton),
    Release(MouseButton),
    /// Movement with a button held down.
    Drag(MouseButton),
    /// Movement with no button held.
    Move,
    WheelUp,
    WheelDown,
}
