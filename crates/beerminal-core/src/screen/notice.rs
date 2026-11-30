//! A one-line message shown over the bottom row of the screen.

use super::cell::{Cell, CellFlags};
use super::geometry::GridPoint;
use super::snapshot::ScreenSnapshot;

/// Replaces the last row of `snapshot` with `text`, drawn in inverse colors.
///
/// The text is truncated to the grid width; control characters are dropped.
pub fn overlay_notice(snapshot: &mut ScreenSnapshot, text: &str) {
    let size = snapshot.size();
    let row = size.rows.saturating_sub(1);
    let mut flags = CellFlags::INVERSE;
    flags.insert(CellFlags::BOLD);
    let mut chars = std::iter::once(' ').chain(text.chars().filter(|ch| !ch.is_control()));
    for col in 0..size.cols {
        let ch = chars.next().unwrap_or(' ');
        snapshot.set(
            GridPoint { col, row },
            Cell {
                ch,
                flags,
                ..Cell::BLANK
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::GridSize;

    fn row_text(snapshot: &ScreenSnapshot, row: u16) -> String {
        snapshot.row(row).iter().map(|cell| cell.ch).collect()
    }

    #[test]
    fn notice_fills_the_last_row_only() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(8, 2));
        overlay_notice(&mut snapshot, "hola");
        assert_eq!(row_text(&snapshot, 0), "        ");
        assert_eq!(row_text(&snapshot, 1), " hola   ");
        assert!(snapshot
            .row(1)
            .iter()
            .all(|cell| cell.flags.contains(CellFlags::INVERSE)));
    }

    #[test]
    fn long_or_unsafe_text_is_truncated_and_cleaned() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(6, 1));
        overlay_notice(&mut snapshot, "ab\x1b[0mcdefgh");
        assert_eq!(row_text(&snapshot, 0), " ab[0m");
    }
}
