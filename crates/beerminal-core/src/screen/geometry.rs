//! Grid and pixel measurements.

/// Size of the terminal grid in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSize {
    pub cols: u16,
    pub rows: u16,
}

impl GridSize {
    pub const MIN_COLS: u16 = 2;
    pub const MIN_ROWS: u16 = 1;

    /// Builds a size, clamping to the smallest grid a terminal can work with.
    #[must_use]
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols: cols.max(Self::MIN_COLS),
            rows: rows.max(Self::MIN_ROWS),
        }
    }

    /// The grid that fits in an area of `width` x `height` pixels.
    #[must_use]
    pub fn fitting(width: f32, height: f32, cell: CellPixels) -> Self {
        let count = |available: f32, unit: f32| {
            if unit <= 0.0 || !available.is_finite() || available <= 0.0 {
                return 0;
            }
            (available / unit).floor().min(f32::from(u16::MAX)) as u16
        };
        Self::new(count(width, cell.width), count(height, cell.height))
    }

    #[must_use]
    pub fn cell_count(self) -> usize {
        usize::from(self.cols) * usize::from(self.rows)
    }
}

/// Pixel size of one character cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellPixels {
    pub width: f32,
    pub height: f32,
}

/// A position in the visible grid, zero-based from the top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPoint {
    pub col: u16,
    pub row: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: CellPixels = CellPixels {
        width: 8.0,
        height: 16.0,
    };

    #[test]
    fn fitting_floors_partial_cells() {
        assert_eq!(
            GridSize::fitting(807.0, 495.0, CELL),
            GridSize {
                cols: 100,
                rows: 30
            }
        );
    }

    #[test]
    fn fitting_never_goes_below_minimum() {
        assert_eq!(
            GridSize::fitting(0.0, -5.0, CELL),
            GridSize { cols: 2, rows: 1 }
        );
        let degenerate = CellPixels {
            width: 0.0,
            height: 0.0,
        };
        assert_eq!(
            GridSize::fitting(800.0, 600.0, degenerate),
            GridSize { cols: 2, rows: 1 }
        );
    }
}
