//! Final colors of a cell once its attributes are applied.

use super::palette::Palette;
use crate::screen::{Cell, CellFlags, Rgb};

/// The concrete colors a renderer should use for one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedColors {
    pub foreground: Rgb,
    pub background: Rgb,
}

/// Applies the palette and the inverse, dim and selection attributes to a cell's colors.
#[must_use]
pub fn resolve_cell_colors(cell: &Cell, palette: &Palette) -> ResolvedColors {
    let mut foreground = palette.resolve(cell.fg);
    let mut background = palette.resolve(cell.bg);
    if cell.flags.contains(CellFlags::INVERSE) {
        std::mem::swap(&mut foreground, &mut background);
    }
    if cell.flags.contains(CellFlags::DIM) {
        foreground = foreground.dimmed();
    }
    if cell.flags.contains(CellFlags::SELECTED) {
        background = palette.selection;
    }
    ResolvedColors {
        foreground,
        background,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Color;

    #[test]
    fn inverse_swaps_colors() {
        let palette = Palette::default_dark();
        let cell = Cell {
            flags: CellFlags::INVERSE,
            ..Cell::BLANK
        };
        let colors = resolve_cell_colors(&cell, &palette);
        assert_eq!(colors.foreground, palette.background);
        assert_eq!(colors.background, palette.foreground);
    }

    #[test]
    fn selection_overrides_the_background() {
        let palette = Palette::default_dark();
        let cell = Cell {
            bg: Color::Indexed(1),
            flags: CellFlags::SELECTED,
            ..Cell::BLANK
        };
        let colors = resolve_cell_colors(&cell, &palette);
        assert_eq!(colors.background, palette.selection);
        assert_eq!(colors.foreground, palette.foreground);
    }

    #[test]
    fn dim_darkens_only_the_foreground() {
        let palette = Palette::default_dark();
        let white = Color::Rgb(Rgb::new(255, 255, 255));
        let cell = Cell {
            fg: white,
            flags: CellFlags::DIM,
            ..Cell::BLANK
        };
        let colors = resolve_cell_colors(&cell, &palette);
        assert_eq!(colors.foreground, Rgb::new(170, 170, 170));
        assert_eq!(colors.background, palette.background);
    }
}
