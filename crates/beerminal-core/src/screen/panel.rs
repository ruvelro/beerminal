//! A list of lines shown over the bottom rows of the screen.

use super::cell::{Cell, CellFlags};
use super::color::Color;
use super::geometry::GridPoint;
use super::snapshot::ScreenSnapshot;

/// One line of a panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelLine {
    pub text: String,
    pub selected: bool,
    /// Drawn in the theme's muted color (for headers and hints).
    pub muted: bool,
}

/// Draws `lines` over the bottom rows of `snapshot`, the last line on the
/// last row. If the cursor would be covered, the content is shifted up so
/// the prompt stays visible.
pub fn overlay_panel(snapshot: &mut ScreenSnapshot, lines: &[PanelLine]) {
    let size = snapshot.size();
    let height = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .min(size.rows.saturating_sub(1));
    let first_row = size.rows - height;
    if let Some(cursor) = snapshot.cursor {
        snapshot.scroll_up((cursor.point.row + 1).saturating_sub(first_row));
    }
    let shown = &lines[lines.len() - usize::from(height)..];
    for (line, row) in shown.iter().zip(first_row..) {
        let flags = if line.selected {
            CellFlags::INVERSE
        } else {
            CellFlags::NONE
        };
        let fg = if line.muted {
            Color::Indexed(8)
        } else {
            Color::Foreground
        };
        let mut chars = std::iter::once(' ').chain(line.text.chars().filter(|ch| !ch.is_control()));
        for col in 0..size.cols {
            let ch = chars.next().unwrap_or(' ');
            snapshot.set(
                GridPoint { col, row },
                Cell {
                    ch,
                    fg,
                    bg: Color::Background,
                    flags,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{Cursor, CursorShape, GridSize};

    fn line(text: &str, selected: bool) -> PanelLine {
        PanelLine {
            text: text.to_owned(),
            selected,
            muted: false,
        }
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

    #[test]
    fn panel_takes_the_bottom_rows() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(10, 5));
        overlay_panel(&mut snapshot, &[line("uno", false), line("dos", true)]);
        assert_eq!(row_text(&snapshot, 3), " uno");
        assert_eq!(row_text(&snapshot, 4), " dos");
        assert!(snapshot.row(4)[0].flags.contains(CellFlags::INVERSE));
        assert!(!snapshot.row(3)[0].flags.contains(CellFlags::INVERSE));
    }

    #[test]
    fn a_prompt_under_the_panel_is_moved_above_it() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(10, 5));
        let prompt = GridPoint { col: 0, row: 4 };
        snapshot.set(
            prompt,
            Cell {
                ch: '>',
                ..Cell::BLANK
            },
        );
        snapshot.cursor = Some(Cursor {
            point: prompt,
            shape: CursorShape::Block,
        });
        overlay_panel(&mut snapshot, &[line("a", false), line("b", false)]);
        assert_eq!(row_text(&snapshot, 2), ">");
        assert_eq!(snapshot.cursor.unwrap().point.row, 2);
    }

    #[test]
    fn tall_panels_keep_their_last_lines() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(10, 3));
        let lines: Vec<PanelLine> = ["a", "b", "c", "d"]
            .iter()
            .map(|t| line(t, false))
            .collect();
        overlay_panel(&mut snapshot, &lines);
        assert_eq!(row_text(&snapshot, 1), " c");
        assert_eq!(row_text(&snapshot, 2), " d");
    }
}
