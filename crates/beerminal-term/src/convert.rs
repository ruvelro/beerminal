//! Conversion of emulator cells into the core's screen model.

use alacritty_terminal::term::cell::{Cell as TermCell, Flags};
use alacritty_terminal::vte::ansi::{
    Color as TermColor, CursorShape as TermCursorShape, NamedColor,
};
use beerminal_core::screen::{Cell, CellFlags, Color, CursorShape, Rgb};

pub(crate) fn cell(source: &TermCell) -> Cell {
    Cell {
        ch: source.c,
        fg: color(source.fg),
        bg: color(source.bg),
        flags: flags(source.flags),
    }
}

/// `None` when the program has hidden the cursor.
pub(crate) fn cursor_shape(shape: TermCursorShape) -> Option<CursorShape> {
    match shape {
        TermCursorShape::Block => Some(CursorShape::Block),
        TermCursorShape::Underline => Some(CursorShape::Underline),
        TermCursorShape::Beam => Some(CursorShape::Beam),
        TermCursorShape::HollowBlock => Some(CursorShape::HollowBlock),
        TermCursorShape::Hidden => None,
    }
}

fn color(source: TermColor) -> Color {
    match source {
        TermColor::Spec(rgb) => Color::Rgb(Rgb::new(rgb.r, rgb.g, rgb.b)),
        TermColor::Indexed(index) => Color::Indexed(index),
        TermColor::Named(named) => named_color(named),
    }
}

fn named_color(named: NamedColor) -> Color {
    match named {
        NamedColor::Background => Color::Background,
        NamedColor::Foreground
        | NamedColor::Cursor
        | NamedColor::BrightForeground
        | NamedColor::DimForeground => Color::Foreground,
        NamedColor::DimBlack => Color::Indexed(0),
        NamedColor::DimRed => Color::Indexed(1),
        NamedColor::DimGreen => Color::Indexed(2),
        NamedColor::DimYellow => Color::Indexed(3),
        NamedColor::DimBlue => Color::Indexed(4),
        NamedColor::DimMagenta => Color::Indexed(5),
        NamedColor::DimCyan => Color::Indexed(6),
        NamedColor::DimWhite => Color::Indexed(7),
        ansi => Color::Indexed(ansi as u8),
    }
}

fn flags(source: Flags) -> CellFlags {
    const MAPPING: [(Flags, CellFlags); 8] = [
        (Flags::BOLD, CellFlags::BOLD),
        (Flags::ITALIC, CellFlags::ITALIC),
        (Flags::ALL_UNDERLINES, CellFlags::UNDERLINE),
        (Flags::INVERSE, CellFlags::INVERSE),
        (Flags::DIM, CellFlags::DIM),
        (Flags::HIDDEN, CellFlags::HIDDEN),
        (Flags::STRIKEOUT, CellFlags::STRIKEOUT),
        (Flags::WIDE_CHAR_SPACER, CellFlags::WIDE_SPACER),
    ];
    let mut result = CellFlags::NONE;
    for (from, to) in MAPPING {
        if source.intersects(from) {
            result.insert(to);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_ansi_colors_map_to_their_index() {
        assert_eq!(
            color(TermColor::Named(NamedColor::Black)),
            Color::Indexed(0)
        );
        assert_eq!(
            color(TermColor::Named(NamedColor::BrightWhite)),
            Color::Indexed(15)
        );
        assert_eq!(
            color(TermColor::Named(NamedColor::DimRed)),
            Color::Indexed(1)
        );
        assert_eq!(
            color(TermColor::Named(NamedColor::Background)),
            Color::Background
        );
    }

    #[test]
    fn any_underline_style_is_an_underline() {
        assert!(flags(Flags::UNDERCURL).contains(CellFlags::UNDERLINE));
        assert!(flags(Flags::BOLD | Flags::INVERSE).contains(CellFlags::INVERSE));
        assert_eq!(flags(Flags::empty()), CellFlags::NONE);
    }

    #[test]
    fn hidden_cursor_has_no_shape() {
        assert_eq!(cursor_shape(TermCursorShape::Hidden), None);
        assert_eq!(cursor_shape(TermCursorShape::Beam), Some(CursorShape::Beam));
    }
}
