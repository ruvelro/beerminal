//! Draws the edited line on top of a screen snapshot.

use super::layout::{layout_line, StyledChar, TextStyle};
use crate::highlight::TokenKind;
use crate::screen::{Cell, CellFlags, Color, Cursor, GridPoint, ScreenSnapshot};

/// Draws `chars` starting where the terminal's cursor is (right after the
/// prompt) and moves the cursor to the editing position `cursor` (an index
/// into `chars`). Does nothing if the cursor is not visible.
///
/// If the text needs more rows than there are below the prompt, the screen
/// content is shifted up; this is only visual and the shell is not aware of it.
pub fn overlay_editor(snapshot: &mut ScreenSnapshot, chars: &[StyledChar], cursor: usize) {
    let Some(terminal_cursor) = snapshot.cursor else {
        return;
    };
    let size = snapshot.size();
    let layout = layout_line(chars, cursor, terminal_cursor.point.col, size.cols);

    let needed = terminal_cursor.point.row.saturating_add(layout.rows);
    let overflow = needed.saturating_sub(size.rows);
    snapshot.scroll_up(overflow);
    // Rows of the layout that would fall above the screen are not drawn.
    let origin = i32::from(terminal_cursor.point.row) - i32::from(overflow);
    let screen_row = |row: u16| u16::try_from(origin + i32::from(row)).ok();

    for placed in &layout.chars {
        let Some(row) = screen_row(placed.row) else {
            continue;
        };
        let (fg, flags) = style_colors(placed.style);
        let point = GridPoint {
            col: placed.col,
            row,
        };
        snapshot.set(
            point,
            Cell {
                ch: placed.ch,
                fg,
                bg: Color::Background,
                flags,
            },
        );
        if placed.width == 2 {
            let spacer = Cell {
                flags: CellFlags::WIDE_SPACER,
                ..Cell::BLANK
            };
            snapshot.set(
                GridPoint {
                    col: placed.col + 1,
                    row,
                },
                spacer,
            );
        }
    }
    snapshot.cursor = screen_row(layout.cursor.0).map(|row| Cursor {
        point: GridPoint {
            col: layout.cursor.1,
            row,
        },
        shape: terminal_cursor.shape,
    });
}

/// Colors are taken from the theme's ANSI palette, so every theme highlights sensibly.
fn style_colors(style: TextStyle) -> (Color, CellFlags) {
    let plain = CellFlags::NONE;
    match style {
        TextStyle::Plain | TextStyle::Token(TokenKind::Text) => (Color::Foreground, plain),
        TextStyle::Ghost | TextStyle::Token(TokenKind::Comment) => (Color::Indexed(8), plain),
        TextStyle::Token(TokenKind::Command) => (Color::Indexed(2), CellFlags::BOLD),
        TextStyle::Token(TokenKind::UnknownCommand) => (Color::Indexed(1), plain),
        TextStyle::Token(TokenKind::Option) => (Color::Indexed(6), plain),
        TextStyle::Token(TokenKind::String) => (Color::Indexed(3), plain),
        TextStyle::Token(TokenKind::Variable) => (Color::Indexed(5), plain),
        TextStyle::Token(TokenKind::Operator) => (Color::Indexed(4), plain),
        TextStyle::Token(TokenKind::Path) => (Color::Foreground, CellFlags::UNDERLINE),
        TextStyle::Token(TokenKind::Error) => (Color::Indexed(1), CellFlags::UNDERLINE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{CursorShape, GridSize};

    fn snapshot_with_prompt(rows: u16, prompt_row: u16) -> ScreenSnapshot {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(10, rows));
        for row in 0..rows {
            let ch = char::from(b'0' + (row % 10) as u8);
            snapshot.set(GridPoint { col: 0, row }, Cell { ch, ..Cell::BLANK });
        }
        snapshot.set(
            GridPoint {
                col: 0,
                row: prompt_row,
            },
            Cell {
                ch: '>',
                ..Cell::BLANK
            },
        );
        snapshot.cursor = Some(Cursor {
            point: GridPoint {
                col: 2,
                row: prompt_row,
            },
            shape: CursorShape::Block,
        });
        snapshot
    }

    fn row_text(snapshot: &ScreenSnapshot, row: u16) -> String {
        snapshot
            .row(row)
            .iter()
            .map(|cell| cell.ch)
            .collect::<String>()
            .trim_end()
            .to_owned()
    }

    fn chars(text: &str, style: TextStyle) -> Vec<StyledChar> {
        text.chars().map(|ch| StyledChar { ch, style }).collect()
    }

    #[test]
    fn text_is_drawn_after_the_prompt_with_the_cursor_inside() {
        let mut snapshot = snapshot_with_prompt(4, 1);
        overlay_editor(
            &mut snapshot,
            &chars("ls", TextStyle::Token(TokenKind::Command)),
            1,
        );
        assert_eq!(row_text(&snapshot, 1), "> ls");
        let cell = snapshot.cell(GridPoint { col: 2, row: 1 }).unwrap();
        assert_eq!(cell.fg, Color::Indexed(2));
        assert_eq!(snapshot.cursor.unwrap().point, GridPoint { col: 3, row: 1 });
    }

    #[test]
    fn long_text_at_the_bottom_shifts_the_screen_up() {
        let mut snapshot = snapshot_with_prompt(3, 2);
        overlay_editor(&mut snapshot, &chars("abcdefghijkl", TextStyle::Plain), 12);
        assert_eq!(row_text(&snapshot, 0), "1");
        assert_eq!(row_text(&snapshot, 1), "> abcdefgh");
        assert_eq!(row_text(&snapshot, 2), "ijkl");
        assert_eq!(snapshot.cursor.unwrap().point, GridPoint { col: 4, row: 2 });
    }

    #[test]
    fn hidden_cursor_means_nothing_is_drawn() {
        let mut snapshot = snapshot_with_prompt(3, 1);
        snapshot.cursor = None;
        let before = snapshot.clone();
        overlay_editor(&mut snapshot, &chars("ls", TextStyle::Plain), 0);
        assert_eq!(snapshot, before);
    }
}
