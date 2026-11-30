//! Size conversions between the core model and the emulator.

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::grid::Dimensions;
use beerminal_core::screen::{CellPixels, GridSize};

/// Grid size in the form the emulator's `Term` expects.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TermDimensions(pub GridSize);

impl Dimensions for TermDimensions {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.0.rows)
    }

    fn columns(&self) -> usize {
        usize::from(self.0.cols)
    }
}

/// Size in the form the PTY expects (cells plus pixel size of a cell).
pub(crate) fn window_size(size: GridSize, cell: CellPixels) -> WindowSize {
    WindowSize {
        num_lines: size.rows,
        num_cols: size.cols,
        cell_width: pixels(cell.width),
        cell_height: pixels(cell.height),
    }
}

fn pixels(value: f32) -> u16 {
    if value.is_finite() && value > 0.0 {
        value.round().min(f32::from(u16::MAX)) as u16
    } else {
        0
    }
}
