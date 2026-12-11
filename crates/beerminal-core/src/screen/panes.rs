//! Several terminals sharing one area of the window, side by side or
//! stacked, with a line of one cell between them.

use super::cell::{Cell, CellFlags};
use super::color::Color;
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

/// Whether `area` has room for `count` panes that are worth having.
#[must_use]
pub fn panes_fit(area: GridSize, direction: SplitDirection, count: usize) -> bool {
    let (length, minimum) = match direction {
        SplitDirection::SideBySide => (area.cols, PaneArea::MIN.cols),
        SplitDirection::Stacked => (area.rows, PaneArea::MIN.rows),
    };
    let needed = count.saturating_mul(usize::from(minimum) + 1).saturating_sub(1);
    count > 0 && needed <= usize::from(length)
}

/// Shares `area` among `count` panes of about the same size, leaving a line
/// of one cell between neighbours. In an area too small for them (see
/// [`panes_fit`]) the last ones fall partly or wholly outside it.
#[must_use]
pub fn pane_areas(area: GridSize, direction: SplitDirection, count: usize) -> Vec<PaneArea> {
    let count = u16::try_from(count).unwrap_or(u16::MAX).max(1);
    let length = match direction {
        SplitDirection::SideBySide => area.cols,
        SplitDirection::Stacked => area.rows,
    };
    let usable = length.saturating_sub(count - 1);
    let (share, spare) = (usable / count, usable % count);
    let mut start: u16 = 0;
    let areas = (0..count).map(|index| {
        // The cells left over go to the first panes, one each.
        let length = (share + u16::from(index < spare)).max(1);
        let pane = match direction {
            SplitDirection::SideBySide => PaneArea {
                origin: GridPoint { col: start, row: 0 },
                size: GridSize { cols: length, rows: area.rows },
            },
            SplitDirection::Stacked => PaneArea {
                origin: GridPoint { col: 0, row: start },
                size: GridSize { cols: area.cols, rows: length },
            },
        };
        start = start.saturating_add(length + 1);
        pane
    });
    areas.collect()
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

    /// Draws the lines between `areas`, in the color `line`.
    pub fn divide(&mut self, areas: &[PaneArea], direction: SplitDirection, line: Color) {
        let size = self.size();
        for area in areas.iter().skip(1) {
            let cell = |ch| Cell { ch, fg: line, ..Cell::BLANK };
            match direction {
                SplitDirection::SideBySide => {
                    let col = area.origin.col.saturating_sub(1);
                    (0..size.rows).for_each(|row| self.set(GridPoint { col, row }, cell('│')));
                }
                SplitDirection::Stacked => {
                    let row = area.origin.row.saturating_sub(1);
                    (0..size.cols).for_each(|col| self.set(GridPoint { col, row }, cell('─')));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockSpan, BlockStatus};
    use crate::screen::{Cursor, CursorShape};

    fn sizes(areas: &[PaneArea]) -> Vec<(u16, u16, u16, u16)> {
        areas
            .iter()
            .map(|area| (area.origin.col, area.origin.row, area.size.cols, area.size.rows))
            .collect()
    }

    #[test]
    fn the_area_is_shared_evenly_with_a_line_between_panes() {
        let area = GridSize::new(81, 24);
        let two = pane_areas(area, SplitDirection::SideBySide, 2);
        assert_eq!(sizes(&two), [(0, 0, 40, 24), (41, 0, 40, 24)]);
        let three = pane_areas(area, SplitDirection::SideBySide, 3);
        assert_eq!(sizes(&three), [(0, 0, 27, 24), (28, 0, 26, 24), (55, 0, 26, 24)]);
        let stacked = pane_areas(area, SplitDirection::Stacked, 2);
        assert_eq!(sizes(&stacked), [(0, 0, 81, 12), (0, 13, 81, 11)]);
        assert_eq!(sizes(&pane_areas(area, SplitDirection::Stacked, 1)), [(0, 0, 81, 24)]);
    }

    #[test]
    fn panes_that_would_be_too_small_are_refused() {
        let area = GridSize::new(41, 9);
        assert!(panes_fit(area, SplitDirection::SideBySide, 2));
        assert!(!panes_fit(area, SplitDirection::SideBySide, 3));
        assert!(panes_fit(area, SplitDirection::Stacked, 2));
        assert!(!panes_fit(area, SplitDirection::Stacked, 3));
        assert!(!panes_fit(area, SplitDirection::Stacked, 0));
        // Shrunk after splitting, the panes still get a place each.
        let cramped = pane_areas(GridSize::new(5, 9), SplitDirection::SideBySide, 3);
        assert_eq!(sizes(&cramped), [(0, 0, 1, 9), (2, 0, 1, 9), (4, 0, 1, 9)]);
    }

    #[test]
    fn points_are_told_apart_by_pane() {
        let areas = pane_areas(GridSize::new(41, 9), SplitDirection::SideBySide, 2);
        let right = areas[1];
        assert_eq!(right.local(GridPoint { col: 23, row: 4 }), Some(GridPoint { col: 2, row: 4 }));
        assert_eq!(right.local(GridPoint { col: 20, row: 4 }), None, "the line between them");
        assert!(areas[0].contains(GridPoint { col: 19, row: 8 }));
        assert_eq!(areas[0].nearest(GridPoint { col: 30, row: 40 }), GridPoint { col: 19, row: 8 });
        assert_eq!(right.nearest(GridPoint { col: 3, row: 2 }), GridPoint { col: 0, row: 2 });
    }

    #[test]
    fn panes_are_drawn_in_their_place_and_only_the_focused_one_has_the_cursor() {
        let area = GridSize::new(41, 4);
        let areas = pane_areas(area, SplitDirection::SideBySide, 2);
        let mut left = ScreenSnapshot::new(areas[0].size);
        left.set(GridPoint { col: 0, row: 0 }, Cell { ch: 'a', ..Cell::BLANK });
        left.cursor =
            Some(Cursor { point: GridPoint { col: 1, row: 0 }, shape: CursorShape::Block });
        let mut right = ScreenSnapshot::new(areas[1].size);
        right.set(GridPoint { col: 0, row: 1 }, Cell { ch: 'b', ..Cell::BLANK });
        right.cursor =
            Some(Cursor { point: GridPoint { col: 3, row: 1 }, shape: CursorShape::Block });
        right.block_spans =
            vec![BlockSpan { first_row: 1, last_row: 2, col: 0, status: BlockStatus::Failed }];

        let mut out = ScreenSnapshot::new(area);
        out.place(&left, areas[0], false);
        out.place(&right, areas[1], true);
        out.divide(&areas, SplitDirection::SideBySide, Color::Foreground);

        let shown = out.cell(GridPoint { col: 0, row: 0 }).unwrap();
        assert!(shown.ch == 'a' && shown.flags.contains(CellFlags::DIM), "dimmed: not focused");
        let shown = out.cell(GridPoint { col: 21, row: 1 }).unwrap();
        assert!(shown.ch == 'b' && !shown.flags.contains(CellFlags::DIM));
        assert_eq!(out.cell(GridPoint { col: 20, row: 3 }).unwrap().ch, '│');
        assert_eq!(out.cursor.unwrap().point, GridPoint { col: 24, row: 1 });
        assert_eq!(out.block_spans[0].col, 21);
    }
}
