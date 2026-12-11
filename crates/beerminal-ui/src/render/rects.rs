//! Solid rectangles of a frame: cell backgrounds, underlines and thin cursors.

use beerminal_core::block::{BlockSpan, BlockStatus};
use beerminal_core::screen::{Cell, CellFlags, CursorShape, Rgb, ScreenSnapshot};
use beerminal_core::theme::{resolve_cell_colors, Palette};

use crate::layout::Layout;

/// A filled rectangle, positioned relative to the grid's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: Rgb,
}

/// Fills `out` with every rectangle needed to draw `snapshot`.
pub(crate) fn collect_rects(
    snapshot: &ScreenSnapshot,
    palette: &Palette,
    layout: &Layout,
    out: &mut Vec<Rect>,
) {
    out.clear();
    push_header_strip(snapshot, palette, layout, out);
    push_footer_strip(snapshot, palette, layout, out);
    for row in 0..snapshot.size().rows {
        for (col, cell) in snapshot.row(row).iter().enumerate() {
            push_cell_rects(cell, col as f32, f32::from(row), palette, layout, out);
        }
    }
    push_thin_cursor(snapshot, palette, layout, out);
    for span in &snapshot.block_spans {
        push_block_mark(span, palette, layout, out);
    }
}

fn push_cell_rects(
    cell: &Cell,
    col: f32,
    row: f32,
    palette: &Palette,
    layout: &Layout,
    out: &mut Vec<Rect>,
) {
    let colors = resolve_cell_colors(cell, palette);
    let (x, y) = (col * layout.cell.width, layout.row_top(row));
    let (width, height) = (layout.cell.width, layout.row_height(row));
    let in_header = layout.header_extra > 0.0 && row < 1.0;
    let stroke = layout.stroke();

    // Over the header strip even the default background has to be painted.
    if colors.background != palette.background || in_header {
        out.push(Rect { x, y, width, height, color: colors.background });
    }
    if cell.flags.contains(CellFlags::HIDDEN) {
        return;
    }
    if cell.flags.contains(CellFlags::UNDERLINE) {
        let y = y + height - 2.0 * stroke;
        out.push(Rect { x, y, width, height: stroke, color: colors.foreground });
    }
    if cell.flags.contains(CellFlags::STRIKEOUT) {
        let y = y + (height / 2.0).floor();
        out.push(Rect { x, y, width, height: stroke, color: colors.foreground });
    }
}

/// With a tab bar, its color fills the window's top edge and side margins
/// too, so the bar spans the whole width instead of floating in the padding.
fn push_header_strip(
    snapshot: &ScreenSnapshot,
    palette: &Palette,
    layout: &Layout,
    out: &mut Vec<Rect>,
) {
    let Some(last) = snapshot.row(0).last().filter(|_| layout.header_extra > 0.0) else {
        return;
    };
    push_strip(
        snapshot.size().cols,
        -layout.padding,
        layout.padding + layout.row_height(0.0),
        resolve_cell_colors(last, palette).background,
        layout,
        out,
    );
}

/// With a status bar, its color fills the side margins and everything
/// below it, so it sits on the window's bottom edge.
fn push_footer_strip(
    snapshot: &ScreenSnapshot,
    palette: &Palette,
    layout: &Layout,
    out: &mut Vec<Rect>,
) {
    let last_row = snapshot.size().rows.saturating_sub(1);
    let Some(last) = snapshot.row(last_row).last().filter(|_| layout.footer) else {
        return;
    };
    push_strip(
        snapshot.size().cols,
        layout.row_top(f32::from(last_row)),
        // Down past the window's edge: whatever is outside is not drawn.
        2.0 * layout.cell.height + 2.0 * layout.padding,
        resolve_cell_colors(last, palette).background,
        layout,
        out,
    );
}

/// A band across the whole window, margins included, at `y`.
///
/// It is laid as one piece per column rather than as a single rectangle:
/// every rectangle is rasterized into the glyph atlas at its own size, and
/// the atlas is a square that grows to fit its widest entry and never
/// shrinks. One window-wide piece would make it as wide as the window
/// (tens of megabytes on a large screen); pieces one cell wide all share
/// one small cached shape.
fn push_strip(columns: u16, y: f32, height: f32, color: Rgb, layout: &Layout, out: &mut Vec<Rect>) {
    let cell = layout.cell.width;
    if layout.padding > 0.0 {
        out.push(Rect { x: -layout.padding, y, width: layout.padding, height, color });
    }
    out.extend((0..columns).map(|col| Rect {
        x: f32::from(col) * cell,
        y,
        width: cell,
        height,
        color,
    }));
    // The partial column a window can have at its right edge, and the margin.
    let x = f32::from(columns) * cell;
    out.push(Rect { x, y, width: cell + layout.padding, height, color });
}

/// A bar in the left margin next to every row of a command block, red if
/// the command failed. Drawn row by row so all pieces share one cached shape.
fn push_block_mark(span: &BlockSpan, palette: &Palette, layout: &Layout, out: &mut Vec<Rect>) {
    let width = layout.stroke() * 2.0;
    if layout.padding < width * 2.0 {
        // No margin to draw in.
        return;
    }
    let color = match span.status {
        BlockStatus::Failed => palette.ansi[1],
        BlockStatus::Running | BlockStatus::Succeeded => palette.ansi[8],
    };
    // In the left margin; for a terminal further right, on the line that
    // separates it from its neighbour.
    let x = match span.col {
        0 => -((layout.padding + width) / 2.0).round(),
        col => ((f32::from(col) - 0.5) * layout.cell.width - width / 2.0).round(),
    };
    for row in span.first_row..=span.last_row {
        let y = layout.row_top(f32::from(row));
        out.push(Rect { x, y, width, height: layout.cell.height, color });
    }
}

/// Beam and underline cursors; block cursors are painted into the cells instead.
fn push_thin_cursor(
    snapshot: &ScreenSnapshot,
    palette: &Palette,
    layout: &Layout,
    out: &mut Vec<Rect>,
) {
    let Some(cursor) = snapshot.cursor else {
        return;
    };
    let x = f32::from(cursor.point.col) * layout.cell.width;
    let y = layout.row_top(f32::from(cursor.point.row));
    let stroke = layout.stroke() * 2.0;
    let color = palette.cursor;
    match cursor.shape {
        CursorShape::Beam => {
            out.push(Rect { x, y, width: stroke, height: layout.cell.height, color });
        }
        CursorShape::Underline => {
            let y = y + layout.cell.height - stroke;
            out.push(Rect { x, y, width: layout.cell.width, height: stroke, color });
        }
        CursorShape::Block | CursorShape::HollowBlock => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beerminal_core::screen::{CellPixels, Color, Cursor, GridPoint, GridSize};

    const LAYOUT: Layout = Layout {
        cell: CellPixels { width: 10.0, height: 20.0 },
        font_px: 16.0,
        padding: 0.0,
        header_extra: 0.0,
        footer: false,
    };

    fn collect(snapshot: &ScreenSnapshot) -> Vec<Rect> {
        let mut rects = Vec::new();
        collect_rects(snapshot, &Palette::default_dark(), &LAYOUT, &mut rects);
        rects
    }

    #[test]
    fn default_background_needs_no_rectangles() {
        assert!(collect(&ScreenSnapshot::new(GridSize::new(4, 2))).is_empty());
    }

    #[test]
    fn colored_background_is_placed_on_its_cell() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(4, 2));
        let cell = Cell { bg: Color::Indexed(4), ..Cell::BLANK };
        snapshot.set(GridPoint { col: 2, row: 1 }, cell);
        let rects = collect(&snapshot);
        assert_eq!(rects.len(), 1);
        assert_eq!((rects[0].x, rects[0].y), (20.0, 20.0));
        assert_eq!((rects[0].width, rects[0].height), (10.0, 20.0));
        assert_eq!(rects[0].color, Palette::default_dark().ansi[4]);
    }

    #[test]
    fn block_marks_sit_in_the_margin_and_failures_are_red() {
        let layout = Layout { padding: 8.0, ..LAYOUT };
        let palette = Palette::default_dark();
        let mut snapshot = ScreenSnapshot::new(GridSize::new(4, 4));
        snapshot.block_spans = vec![
            BlockSpan { first_row: 0, last_row: 1, col: 0, status: BlockStatus::Succeeded },
            BlockSpan { first_row: 2, last_row: 2, col: 0, status: BlockStatus::Failed },
        ];
        let mut rects = Vec::new();
        collect_rects(&snapshot, &palette, &layout, &mut rects);
        assert_eq!(rects.len(), 3);
        assert!(rects.iter().all(|rect| rect.x < 0.0 && rect.x + rect.width <= 0.0));
        assert_eq!(rects[2].color, palette.ansi[1]);
        assert_eq!(rects[2].y, 40.0);

        // Without a margin there is nowhere to draw them.
        collect_rects(&snapshot, &palette, &LAYOUT, &mut rects);
        assert!(rects.is_empty());
    }

    #[test]
    fn underline_and_beam_cursor_are_thin() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(4, 2));
        let origin = GridPoint { col: 0, row: 0 };
        snapshot.set(origin, Cell { ch: 'a', flags: CellFlags::UNDERLINE, ..Cell::BLANK });
        snapshot.cursor = Some(Cursor { point: origin, shape: CursorShape::Beam });
        let rects = collect(&snapshot);
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].height, 1.0);
        assert_eq!((rects[1].width, rects[1].height), (2.0, 20.0));
    }

    #[test]
    fn bars_span_the_window_without_any_wide_rectangle() {
        let layout = Layout { padding: 6.0, header_extra: 8.0, footer: true, ..LAYOUT };
        let snapshot = ScreenSnapshot::new(GridSize::new(300, 4));
        let mut rects = Vec::new();
        collect_rects(&snapshot, &Palette::default_dark(), &layout, &mut rects);

        let widest = rects.iter().map(|rect| rect.width).fold(0.0, f32::max);
        assert!(widest <= layout.cell.width + layout.padding, "a {widest} px wide rectangle");
        for y in [-6.0, layout.row_top(3.0)] {
            let mut band: Vec<&Rect> = rects.iter().filter(|rect| rect.y == y).collect();
            band.sort_by(|a, b| a.x.total_cmp(&b.x));
            assert_eq!(band.first().map(|rect| rect.x), Some(-6.0));
            assert!(band.windows(2).all(|pair| pair[0].x + pair[0].width >= pair[1].x), "a gap");
            let end = band.last().map(|rect| rect.x + rect.width);
            assert_eq!(end, Some(301.0 * 10.0 + 6.0));
        }
    }
}
