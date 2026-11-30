//! A point-in-time copy of the visible terminal grid.

use super::cell::Cell;
use super::geometry::{GridPoint, GridSize};
use crate::block::BlockSpan;

/// How the cursor should be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Underline,
    Beam,
    HollowBlock,
}

/// Cursor position and shape; absent from a snapshot when hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub point: GridPoint,
    pub shape: CursorShape,
}

/// Which mouse events the running program has asked to receive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum MouseTracking {
    #[default]
    Off,
    /// Button presses and releases.
    Click,
    /// Clicks plus movement while a button is held.
    Drag,
    /// Clicks plus all movement.
    Motion,
}

/// Terminal modes that change how user input must be encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TerminalModes {
    pub application_cursor: bool,
    pub bracketed_paste: bool,
    pub alternate_screen: bool,
    pub mouse: MouseTracking,
    /// Mouse events use the SGR encoding, which has no coordinate limit.
    pub sgr_mouse: bool,
    /// The program wants to know when the window gains or loses focus.
    pub focus_events: bool,
    /// In the alternate screen, the wheel should act as arrow keys.
    pub alternate_scroll: bool,
}

/// The visible grid, stored row by row. Reused between frames to avoid allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenSnapshot {
    size: GridSize,
    cells: Vec<Cell>,
    pub cursor: Option<Cursor>,
    pub modes: TerminalModes,
    /// Command blocks that intersect the visible rows.
    pub block_spans: Vec<BlockSpan>,
}

impl ScreenSnapshot {
    #[must_use]
    pub fn new(size: GridSize) -> Self {
        Self {
            size,
            cells: vec![Cell::BLANK; size.cell_count()],
            cursor: None,
            modes: TerminalModes::default(),
            block_spans: Vec::new(),
        }
    }

    #[must_use]
    pub fn size(&self) -> GridSize {
        self.size
    }

    /// Clears the snapshot and adapts it to `size`, keeping its allocation.
    pub fn reset(&mut self, size: GridSize) {
        self.size = size;
        self.cells.clear();
        self.cells.resize(size.cell_count(), Cell::BLANK);
        self.cursor = None;
        self.modes = TerminalModes::default();
        self.block_spans.clear();
    }

    /// Stores `cell` at `point`; positions outside the grid are ignored.
    pub fn set(&mut self, point: GridPoint, cell: Cell) {
        if let Some(index) = self.index_of(point) {
            self.cells[index] = cell;
        }
    }

    /// Moves everything up by `lines` rows, as if the screen had scrolled:
    /// the top rows disappear and blank rows appear at the bottom.
    pub fn scroll_up(&mut self, lines: u16) {
        if lines == 0 {
            return;
        }
        let shift = usize::from(lines.min(self.size.rows)) * usize::from(self.size.cols);
        self.cells.drain(..shift);
        self.cells.resize(self.size.cell_count(), Cell::BLANK);
        self.cursor = self.cursor.and_then(|cursor| {
            let row = cursor.point.row.checked_sub(lines)?;
            Some(Cursor {
                point: GridPoint {
                    row,
                    ..cursor.point
                },
                ..cursor
            })
        });
        self.block_spans.retain_mut(|span| {
            span.first_row = span.first_row.saturating_sub(lines);
            let visible = span.last_row >= lines;
            span.last_row = span.last_row.saturating_sub(lines);
            visible
        });
    }

    /// The cell at `point`, if it is inside the grid.
    #[must_use]
    pub fn cell(&self, point: GridPoint) -> Option<Cell> {
        self.index_of(point).map(|index| self.cells[index])
    }

    /// The cells of one row, or an empty slice if `row` is out of range.
    #[must_use]
    pub fn row(&self, row: u16) -> &[Cell] {
        if row >= self.size.rows {
            return &[];
        }
        let cols = usize::from(self.size.cols);
        let start = usize::from(row) * cols;
        &self.cells[start..start + cols]
    }

    fn index_of(&self, point: GridPoint) -> Option<usize> {
        let in_bounds = point.col < self.size.cols && point.row < self.size.rows;
        in_bounds
            .then(|| usize::from(point.row) * usize::from(self.size.cols) + usize::from(point.col))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(ch: char) -> Cell {
        Cell { ch, ..Cell::BLANK }
    }

    #[test]
    fn set_and_read_back_by_row() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(3, 2));
        snapshot.set(GridPoint { col: 2, row: 1 }, cell('x'));
        assert_eq!(snapshot.row(0), &[Cell::BLANK; 3]);
        assert_eq!(snapshot.row(1)[2], cell('x'));
    }

    #[test]
    fn out_of_bounds_access_is_harmless() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(3, 2));
        snapshot.set(GridPoint { col: 3, row: 0 }, cell('x'));
        snapshot.set(GridPoint { col: 0, row: 2 }, cell('x'));
        assert!(snapshot.row(2).is_empty());
        assert_eq!(snapshot, ScreenSnapshot::new(GridSize::new(3, 2)));
    }

    #[test]
    fn scrolling_up_moves_cells_cursor_and_blocks() {
        use crate::block::{BlockSpan, BlockStatus};
        let mut snapshot = ScreenSnapshot::new(GridSize::new(2, 4));
        snapshot.set(GridPoint { col: 0, row: 2 }, cell('x'));
        snapshot.cursor = Some(Cursor {
            point: GridPoint { col: 1, row: 3 },
            shape: CursorShape::Block,
        });
        let span = |first_row, last_row| BlockSpan {
            first_row,
            last_row,
            status: BlockStatus::Succeeded,
        };
        snapshot.block_spans = vec![span(0, 0), span(1, 3)];

        snapshot.scroll_up(1);
        assert_eq!(snapshot.row(1)[0], cell('x'));
        assert_eq!(snapshot.row(3), &[Cell::BLANK; 2]);
        assert_eq!(snapshot.cursor.unwrap().point, GridPoint { col: 1, row: 2 });
        assert_eq!(snapshot.block_spans, [span(0, 2)]);

        snapshot.scroll_up(9);
        assert_eq!(snapshot.cursor, None);
        assert!(snapshot.block_spans.is_empty());
    }

    #[test]
    fn reset_resizes_and_clears() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(3, 2));
        snapshot.set(GridPoint { col: 0, row: 0 }, cell('x'));
        snapshot.reset(GridSize::new(4, 1));
        assert_eq!(snapshot, ScreenSnapshot::new(GridSize::new(4, 1)));
    }
}
