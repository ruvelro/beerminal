//! xterm mouse reporting.

use super::event::{MouseAction, MouseButton};
use crate::keys::Modifiers;
use crate::screen::{GridPoint, MouseTracking, TerminalModes};

/// Largest coordinate the legacy (non-SGR) encoding can express.
const LEGACY_MAX_COORDINATE: u16 = 222;

/// Returns the report to send to the program, if it asked for this kind of event.
#[must_use]
pub fn encode_mouse(
    action: MouseAction,
    point: GridPoint,
    modifiers: Modifiers,
    modes: TerminalModes,
) -> Option<Vec<u8>> {
    if !is_requested(action, modes.mouse) {
        return None;
    }
    let code = button_code(action) + modifier_bits(modifiers);
    let (column, row) = (point.col + 1, point.row + 1);
    if modes.sgr_mouse {
        let suffix = if matches!(action, MouseAction::Release(_)) {
            'm'
        } else {
            'M'
        };
        return Some(format!("\x1b[<{code};{column};{row}{suffix}").into_bytes());
    }
    encode_legacy(action, code, column, row)
}

/// In the alternate screen, turns wheel movement into arrow keys so pagers
/// and editors scroll. `lines` is positive when scrolling up.
#[must_use]
pub fn wheel_as_arrows(lines: i32, modes: TerminalModes) -> Option<Vec<u8>> {
    let applies =
        modes.alternate_screen && modes.alternate_scroll && modes.mouse == MouseTracking::Off;
    if !applies || lines == 0 {
        return None;
    }
    let direction = if lines > 0 { b'A' } else { b'B' };
    let introducer = if modes.application_cursor { b'O' } else { b'[' };
    let count = lines.unsigned_abs().min(100) as usize;
    Some([0x1b, introducer, direction].repeat(count))
}

fn is_requested(action: MouseAction, tracking: MouseTracking) -> bool {
    let needed = match action {
        MouseAction::Move => MouseTracking::Motion,
        MouseAction::Drag(_) => MouseTracking::Drag,
        _ => MouseTracking::Click,
    };
    tracking >= needed
}

fn button_code(action: MouseAction) -> u16 {
    let button = |button: MouseButton| match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    };
    match action {
        MouseAction::Press(pressed) | MouseAction::Release(pressed) => button(pressed),
        MouseAction::Drag(held) => button(held) + 32,
        MouseAction::Move => 3 + 32,
        MouseAction::WheelUp => 64,
        MouseAction::WheelDown => 65,
    }
}

fn modifier_bits(modifiers: Modifiers) -> u16 {
    u16::from(modifiers.shift) * 4
        + u16::from(modifiers.alt) * 8
        + u16::from(modifiers.control) * 16
}

/// `CSI M` followed by three bytes; releases do not say which button.
fn encode_legacy(action: MouseAction, code: u16, column: u16, row: u16) -> Option<Vec<u8>> {
    if column > LEGACY_MAX_COORDINATE || row > LEGACY_MAX_COORDINATE {
        return None;
    }
    let code = match action {
        MouseAction::Release(released) => code - button_code(MouseAction::Press(released)) + 3,
        _ => code,
    };
    let byte = |value: u16| u8::try_from(value + 32).ok();
    Some(vec![
        0x1b,
        b'[',
        b'M',
        byte(code)?,
        byte(column)?,
        byte(row)?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINT: GridPoint = GridPoint { col: 9, row: 4 };

    fn modes(mouse: MouseTracking, sgr_mouse: bool) -> TerminalModes {
        TerminalModes {
            mouse,
            sgr_mouse,
            ..TerminalModes::default()
        }
    }

    fn encode(action: MouseAction, modes: TerminalModes) -> Option<Vec<u8>> {
        encode_mouse(action, POINT, Modifiers::NONE, modes)
    }

    #[test]
    fn nothing_is_sent_unless_requested() {
        let press = MouseAction::Press(MouseButton::Left);
        assert_eq!(encode(press, modes(MouseTracking::Off, true)), None);
        assert_eq!(
            encode(MouseAction::Move, modes(MouseTracking::Drag, true)),
            None
        );
        let drag = MouseAction::Drag(MouseButton::Left);
        assert_eq!(encode(drag, modes(MouseTracking::Click, true)), None);
    }

    #[test]
    fn sgr_reports_use_one_based_coordinates() {
        let sgr = modes(MouseTracking::Click, true);
        let press = encode(MouseAction::Press(MouseButton::Left), sgr);
        assert_eq!(press, Some(b"\x1b[<0;10;5M".to_vec()));
        let release = encode(MouseAction::Release(MouseButton::Right), sgr);
        assert_eq!(release, Some(b"\x1b[<2;10;5m".to_vec()));
        assert_eq!(
            encode(MouseAction::WheelDown, sgr),
            Some(b"\x1b[<65;10;5M".to_vec())
        );
    }

    #[test]
    fn modifiers_and_drag_add_their_bits() {
        let control = Modifiers {
            control: true,
            ..Modifiers::NONE
        };
        let report = encode_mouse(
            MouseAction::Drag(MouseButton::Left),
            POINT,
            control,
            modes(MouseTracking::Drag, true),
        );
        assert_eq!(report, Some(b"\x1b[<48;10;5M".to_vec()));
    }

    #[test]
    fn legacy_reports_are_offset_by_32() {
        let legacy = modes(MouseTracking::Click, false);
        let press = encode(MouseAction::Press(MouseButton::Left), legacy);
        assert_eq!(press, Some(vec![0x1b, b'[', b'M', 32, 42, 37]));
        let release = encode(MouseAction::Release(MouseButton::Middle), legacy);
        assert_eq!(release, Some(vec![0x1b, b'[', b'M', 35, 42, 37]));
    }

    #[test]
    fn legacy_reports_give_up_beyond_their_range() {
        let far = GridPoint { col: 300, row: 0 };
        let report = encode_mouse(
            MouseAction::Press(MouseButton::Left),
            far,
            Modifiers::NONE,
            modes(MouseTracking::Click, false),
        );
        assert_eq!(report, None);
    }

    #[test]
    fn wheel_becomes_arrows_only_in_the_alternate_screen() {
        let pager = TerminalModes {
            alternate_screen: true,
            alternate_scroll: true,
            ..Default::default()
        };
        assert_eq!(wheel_as_arrows(2, pager), Some(b"\x1b[A\x1b[A".to_vec()));
        assert_eq!(wheel_as_arrows(-1, pager), Some(b"\x1b[B".to_vec()));
        assert_eq!(wheel_as_arrows(1, TerminalModes::default()), None);
        let with_mouse = TerminalModes {
            mouse: MouseTracking::Click,
            ..pager
        };
        assert_eq!(wheel_as_arrows(1, with_mouse), None);
    }
}
