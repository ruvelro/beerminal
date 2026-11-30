//! Where the grid sits inside the window, in physical pixels.

use beerminal_core::ports::CellSide;
use beerminal_core::screen::{CellPixels, GridPoint, GridSize};

/// Pixel geometry of the terminal area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    pub cell: CellPixels,
    pub font_px: f32,
    pub padding: f32,
}

impl Layout {
    /// The grid that fits in a surface of `width` x `height` pixels.
    pub(crate) fn grid_for(&self, width: u32, height: u32) -> GridSize {
        let usable = |total: u32| total as f32 - 2.0 * self.padding;
        GridSize::fitting(usable(width), usable(height), self.cell)
    }

    /// Thickness of underlines and thin cursors.
    pub(crate) fn stroke(&self) -> f32 {
        (self.cell.height / 16.0).round().max(1.0)
    }

    /// The cell under the pixel `(x, y)` and the half of it the pixel is on.
    /// Positions outside the grid are clamped to its nearest edge.
    pub(crate) fn cell_at(&self, x: f64, y: f64, grid: GridSize) -> (GridPoint, CellSide) {
        let column = ((x as f32 - self.padding) / self.cell.width).max(0.0);
        let row = ((y as f32 - self.padding) / self.cell.height).max(0.0);
        let last_col = grid.cols.saturating_sub(1);
        let last_row = grid.rows.saturating_sub(1);

        let beyond_right = column >= f32::from(grid.cols);
        let side = if beyond_right || column.fract() >= 0.5 {
            CellSide::Right
        } else {
            CellSide::Left
        };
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
        cell: CellPixels {
            width: 10.0,
            height: 20.0,
        },
        font_px: 16.0,
        padding: 5.0,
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
