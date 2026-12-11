//! The place of a terminal that shares the window with others, and drawing
//! it there. How the room is shared is in [`super::pane_tree`].

use super::cell::CellFlags;
use super::geometry::{GridPoint, GridSize};
use super::snapshot::ScreenSnapshot;

/// How the panes of a tab share its area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitDirection {
    /// Columns: each pane to the right of the one before.
    #[default]
    SideBySide,
    /// Rows: each pane below the one before.
    Stacked,
}

/// The cells of an area that one pane takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneArea {
    /// Its top left cell.
    pub origin: GridPoint,
    pub size: GridSize,
}

impl PaneArea {
    /// The smallest pane worth having: narrower or shorter, a shell is of no use.
    pub const MIN: GridSize = GridSize { cols: 20, rows: 4 };

    #[must_use]
    pub fn contains(&self, point: GridPoint) -> bool {
        self.local(point).is_some()
    }

    /// `point` of the shared area, as the pane counts it.
    #[must_use]
    pub fn local(&self, point: GridPoint) -> Option<GridPoint> {
        let col = point.col.checked_sub(self.origin.col)?;
        let row = point.row.checked_sub(self.origin.row)?;
        (col < self.size.cols && row < self.size.rows).then_some(GridPoint { col, row })
    }

    /// The cell of the pane nearest to `point`, as the pane counts it.
    #[must_use]
    pub fn nearest(&self, point: GridPoint) -> GridPoint {
        let within = |value: u16, origin: u16, length: u16| {
            value.saturating_sub(origin).min(length.saturating_sub(1))
        };
        GridPoint {
            col: within(point.col, self.origin.col, self.size.cols),
            row: within(point.row, self.origin.row, self.size.rows),
        }
    }
}

impl ScreenSnapshot {
    /// Copies `pane` into `area` of this snapshot. The pane with the
    /// keyboard brings its cursor and modes; the others are drawn dimmed.
    pub fn place(&mut self, pane: &ScreenSnapshot, area: PaneArea, focused: bool) {
        let size = pane.size();
        for row in 0..area.size.rows.min(size.rows) {
            for (col, cell) in (0..area.size.cols).zip(pane.row(row)) {
                let mut cell = *cell;
                if !focused {
                    cell.flags.insert(CellFlags::DIM);
                }
                self.set(
                    GridPoint { col: area.origin.col + col, row: area.origin.row + row },
                    cell,
                );
            }
        }
        self.block_spans.extend(pane.block_spans.iter().map(|span| {
            let mut span = *span;
            span.first_row += area.origin.row;
            span.last_row += area.origin.row;
            span.col += area.origin.col;
            span
        }));
        if focused {
            self.modes = pane.modes;
            self.cursor = pane.cursor.map(|mut cursor| {
                cursor.point.col += area.origin.col;
                cursor.point.row += area.origin.row;
                cursor
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockSpan, BlockStatus};
    use crate::screen::Cell;
    use crate::screen::{Cursor, CursorShape};

    fn area(col: u16, row: u16, cols: u16, rows: u16) -> PaneArea {
        PaneArea { origin: GridPoint { col, row }, size: GridSize { cols, rows } }
    }

    #[test]
    fn points_are_told_apart_by_pane() {
        let (left, right) = (area(0, 0, 20, 9), area(21, 0, 20, 9));
        assert_eq!(right.local(GridPoint { col: 23, row: 4 }), Some(GridPoint { col: 2, row: 4 }));
        assert_eq!(right.local(GridPoint { col: 20, row: 4 }), None, "the line between them");
        assert!(left.contains(GridPoint { col: 19, row: 8 }));
        assert_eq!(left.nearest(GridPoint { col: 30, row: 40 }), GridPoint { col: 19, row: 8 });
        assert_eq!(right.nearest(GridPoint { col: 3, row: 2 }), GridPoint { col: 0, row: 2 });
    }

    #[test]
    fn panes_are_drawn_in_their_place_and_only_the_focused_one_has_the_cursor() {
        let (first, second) = (area(0, 0, 20, 4), area(21, 0, 20, 4));
        let mut left = ScreenSnapshot::new(first.size);
        left.set(GridPoint { col: 0, row: 0 }, Cell { ch: 'a', ..Cell::BLANK });
        left.cursor =
            Some(Cursor { point: GridPoint { col: 1, row: 0 }, shape: CursorShape::Block });
        let mut right = ScreenSnapshot::new(second.size);
        right.set(GridPoint { col: 0, row: 1 }, Cell { ch: 'b', ..Cell::BLANK });
        right.cursor =
            Some(Cursor { point: GridPoint { col: 3, row: 1 }, shape: CursorShape::Block });
        right.block_spans =
            vec![BlockSpan { first_row: 1, last_row: 2, col: 0, status: BlockStatus::Failed }];

        let mut out = ScreenSnapshot::new(GridSize::new(41, 4));
        out.place(&left, first, false);
        out.place(&right, second, true);

        let shown = out.cell(GridPoint { col: 0, row: 0 }).unwrap();
        assert!(shown.ch == 'a' && shown.flags.contains(CellFlags::DIM), "dimmed: not focused");
        let shown = out.cell(GridPoint { col: 21, row: 1 }).unwrap();
        assert!(shown.ch == 'b' && !shown.flags.contains(CellFlags::DIM));
        assert_eq!(out.cursor.unwrap().point, GridPoint { col: 24, row: 1 });
        assert_eq!(out.block_spans[0].col, 21);
    }
}
