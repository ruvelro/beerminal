//! How a block cursor is represented in the screen model.

use super::palette::Palette;
use crate::screen::{Cell, CellFlags, Color, CursorShape, ScreenSnapshot};

/// Recolors the cell under a block cursor so the character stays readable.
///
/// Thin cursors (beam, underline) do not cover the glyph and are left to the renderer.
pub fn paint_block_cursor(snapshot: &mut ScreenSnapshot, palette: &Palette) {
    let Some(cursor) = snapshot.cursor else {
        return;
    };
    if !matches!(cursor.shape, CursorShape::Block | CursorShape::HollowBlock) {
        return;
    }
    let Some(cell) = snapshot.cell(cursor.point) else {
        return;
    };
    let mut flags = CellFlags::NONE;
    for kept in [CellFlags::BOLD, CellFlags::ITALIC, CellFlags::WIDE_SPACER] {
        if cell.flags.contains(kept) {
            flags.insert(kept);
        }
    }
    let painted = Cell {
        ch: cell.ch,
        fg: Color::Rgb(palette.background),
        bg: Color::Rgb(palette.cursor),
        flags,
    };
    snapshot.set(cursor.point, painted);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{Cursor, GridPoint, GridSize};

    const ORIGIN: GridPoint = GridPoint { col: 0, row: 0 };

    fn snapshot_with_cursor(shape: CursorShape) -> ScreenSnapshot {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(2, 1));
        let cell = Cell {
            ch: 'a',
            flags: CellFlags::INVERSE,
            ..Cell::BLANK
        };
        snapshot.set(ORIGIN, cell);
        snapshot.cursor = Some(Cursor {
            point: ORIGIN,
            shape,
        });
        snapshot
    }

    #[test]
    fn block_cursor_recolors_its_cell() {
        let palette = Palette::default_dark();
        let mut snapshot = snapshot_with_cursor(CursorShape::Block);
        paint_block_cursor(&mut snapshot, &palette);
        let cell = snapshot.cell(ORIGIN).unwrap();
        assert_eq!(cell.ch, 'a');
        assert_eq!(cell.bg, Color::Rgb(palette.cursor));
        assert_eq!(cell.fg, Color::Rgb(palette.background));
        assert!(!cell.flags.contains(CellFlags::INVERSE));
    }

    #[test]
    fn thin_cursors_leave_cells_untouched() {
        let mut snapshot = snapshot_with_cursor(CursorShape::Beam);
        let before = snapshot.clone();
        paint_block_cursor(&mut snapshot, &Palette::default_dark());
        assert_eq!(snapshot, before);
    }
}
