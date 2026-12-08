//! Where the grid sits inside the window, in physical pixels.

use beerminal_core::ports::CellSide;
use beerminal_core::screen::{CellPixels, GridPoint, GridSize};

/// Pixel geometry of the terminal area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    pub cell: CellPixels,
    pub font_px: f32,
    pub padding: f32,
    /// Extra height of the first row when it holds the tab bar; 0 otherwise.
    pub header_extra: f32,
    /// The last row holds the status bar.
    pub footer: bool,
}

impl Layout {
    /// The grid that fits in a surface of `width` x `height` pixels.
    pub(crate) fn grid_for(&self, width: u32, height: u32) -> GridSize {
        let usable = |total: u32| total as f32 - 2.0 * self.padding;
        GridSize::fitting(usable(width), usable(height) - self.header_extra, self.cell)
    }

    /// Where row `row` starts, in pixels below the top of the grid.
    pub(crate) fn row_top(&self, row: f32) -> f32 {
        let below_header = if row >= 1.0 { self.header_extra } else { 0.0 };
        row * self.cell.height + below_header
    }

    /// The height of row `row`: the first one is taller when it is the tab bar.
    pub(crate) fn row_height(&self, row: f32) -> f32 {
        if row < 1.0 {
            self.cell.height + self.header_extra
        } else {
            self.cell.height
        }
    }

    /// Where the text of row `row` starts: centred in a taller first row.
    pub(crate) fn text_top(&self, row: f32) -> f32 {
        if row < 1.0 {
            (self.header_extra / 2.0).round()
        } else {
            self.row_top(row)
        }
    }

    /// Thickness of underlines and thin cursors.
    pub(crate) fn stroke(&self) -> f32 {
        (self.cell.height / 16.0).round().max(1.0)
    }

    /// How many rows above (positive) or below (negative) the terminal's
    /// rows the pixel row `y` is; 0 when it is on one of them. `first_row`
    /// is 1 when the tab bar takes the first row of `grid`, 0 otherwise.
    pub(crate) fn rows_outside(&self, y: f64, grid: GridSize, first_row: u16) -> i32 {
        let y = y as f32 - self.padding;
        let top = self.row_top(f32::from(first_row));
        let bottom = self.row_top(f32::from(grid.rows));
        if y < top {
            ((top - y) / self.cell.height).ceil() as i32
        } else if y >= bottom {
            -(((y - bottom) / self.cell.height).floor() as i32 + 1)
        } else {
            0
        }
    }

    /// The cell under the pixel `(x, y)` and the half of it the pixel is on.
    /// Positions outside the grid are clamped to its nearest edge.
    pub(crate) fn cell_at(&self, x: f64, y: f64, grid: GridSize) -> (GridPoint, CellSide) {
        let column = ((x as f32 - self.padding) / self.cell.width).max(0.0);
        let below = y as f32 - self.padding;
        // Past a taller first row, the remaining rows are of normal height.
        let shift = if below >= self.cell.height + self.header_extra {
            self.header_extra
        } else {
            below.clamp(0.0, self.header_extra)
        };
        let row = ((below - shift) / self.cell.height).max(0.0);
        let last_col = grid.cols.saturating_sub(1);
        let last_row = grid.rows.saturating_sub(1);

        let beyond_right = column >= f32::from(grid.cols);
        let side =
            if beyond_right || column.fract() >= 0.5 { CellSide::Right } else { CellSide::Left };
        let point = GridPoint {
            col: (column.floor() as u16).min(last_col),
            row: (row.floor() as u16).min(last_row),
        };
        (point, side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: Layout = Layout {
        cell: CellPixels { width: 10.0, height: 20.0 },
        font_px: 16.0,
        padding: 5.0,
        header_extra: 0.0,
        footer: false,
    };
    const GRID: GridSize = GridSize { cols: 80, rows: 20 };

    #[test]
    fn padding_is_subtracted_on_both_sides() {
        assert_eq!(LAYOUT.grid_for(810, 410), GRID);
        assert_eq!(LAYOUT.grid_for(809, 409), GridSize { cols: 79, rows: 19 });
    }

    #[test]
    fn pixels_map_to_cells_and_sides() {
        let (point, side) = LAYOUT.cell_at(27.0, 46.0, GRID);
        assert_eq!(point, GridPoint { col: 2, row: 2 });
        assert_eq!(side, CellSide::Left);
        assert_eq!(
            LAYOUT.cell_at(33.0, 5.0, GRID),
            (GridPoint { col: 2, row: 0 }, CellSide::Right)
        );
    }

    #[test]
    fn a_taller_first_row_shifts_the_rest_down() {
        let layout = Layout { header_extra: 12.0, ..LAYOUT };
        assert_eq!(layout.grid_for(810, 410 + 12), GRID);
        assert_eq!((layout.row_top(0.0), layout.row_height(0.0)), (0.0, 32.0));
        assert_eq!((layout.row_top(1.0), layout.row_height(1.0)), (32.0, 20.0));
        assert_eq!(layout.text_top(0.0), 6.0, "text is centred in the bar");
        let row_at = |y: f64| layout.cell_at(50.0, y, GRID).0.row;
        assert_eq!(row_at(5.0), 0);
        assert_eq!(row_at(36.0), 0, "the whole bar is row 0");
        assert_eq!(row_at(37.0), 1);
        assert_eq!(row_at(57.0), 2);
    }

    #[test]
    fn rows_outside_the_terminal_are_counted_from_its_edges() {
        // Rows span the pixels 5..405.
        assert_eq!(LAYOUT.rows_outside(5.0, GRID, 0), 0);
        assert_eq!(LAYOUT.rows_outside(404.0, GRID, 0), 0);
        assert_eq!(LAYOUT.rows_outside(4.0, GRID, 0), 1);
        assert_eq!(LAYOUT.rows_outside(-30.0, GRID, 0), 2);
        assert_eq!(LAYOUT.rows_outside(405.0, GRID, 0), -1);
        assert_eq!(LAYOUT.rows_outside(450.0, GRID, 0), -3);
        // With a tab bar of 32 pixels, the bar is above the terminal.
        let layout = Layout { header_extra: 12.0, ..LAYOUT };
        assert_eq!(layout.rows_outside(36.0, GRID, 1), 1);
        assert_eq!(layout.rows_outside(37.0, GRID, 1), 0);
        assert_eq!(layout.rows_outside(417.0, GRID, 1), -1);
    }

    #[test]
    fn positions_outside_the_grid_are_clamped() {
        assert_eq!(
            LAYOUT.cell_at(-50.0, -50.0, GRID),
            (GridPoint { col: 0, row: 0 }, CellSide::Left)
        );
        let (point, side) = LAYOUT.cell_at(5000.0, 5000.0, GRID);
        assert_eq!(point, GridPoint { col: 79, row: 19 });
        assert_eq!(side, CellSide::Right);
    }
}
