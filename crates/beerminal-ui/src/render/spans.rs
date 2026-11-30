//! Splits a row of cells into runs of text that share the same style.

use std::ops::Range;

use beerminal_core::screen::{Cell, CellFlags, Rgb};
use beerminal_core::theme::{resolve_cell_colors, Palette};

/// Visual style of a run of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SpanStyle {
    pub color: Rgb,
    pub bold: bool,
    pub italic: bool,
}

/// A run of `text` (byte range) drawn with one style, starting at `column`.
///
/// Each run is positioned on its own, so a glyph with an unusual width
/// (emoji, symbols from a fallback font) cannot push later text off the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Span {
    pub column: u16,
    pub range: Range<usize>,
    pub style: SpanStyle,
}

/// Writes the row's characters into `text` and returns its styled runs.
///
/// Trailing blank cells are dropped; hidden cells are drawn as spaces.
pub(crate) fn row_spans(cells: &[Cell], palette: &Palette, text: &mut String) -> Vec<Span> {
    text.clear();
    let visible = cells
        .iter()
        .rposition(Cell::has_visible_glyph)
        .map_or(0, |last| last + 1);
    let mut spans: Vec<Span> = Vec::new();

    let mut previous_on_grid = true;
    for (column, cell) in cells[..visible].iter().enumerate() {
        if cell.flags.contains(CellFlags::WIDE_SPACER) {
            continue;
        }
        let ch = if cell.flags.contains(CellFlags::HIDDEN) {
            ' '
        } else {
            cell.ch
        };
        let start = text.len();
        text.push(ch);
        let style = style_of(cell, palette);
        let on_grid = keeps_the_grid(ch);
        match spans.last_mut() {
            Some(last) if last.style == style && on_grid && previous_on_grid => {
                last.range.end = text.len();
            }
            _ => spans.push(Span {
                column: u16::try_from(column).unwrap_or(u16::MAX),
                range: start..text.len(),
                style,
            }),
        }
        previous_on_grid = on_grid;
    }
    spans
}

/// Whether `ch` is drawn by the main font with the standard advance: Latin
/// text and box-drawing characters. Anything else gets a run of its own.
fn keeps_the_grid(ch: char) -> bool {
    ch < '\u{0250}' || ('\u{2500}'..='\u{259f}').contains(&ch)
}

fn style_of(cell: &Cell, palette: &Palette) -> SpanStyle {
    SpanStyle {
        color: resolve_cell_colors(cell, palette).foreground,
        bold: cell.flags.contains(CellFlags::BOLD),
        italic: cell.flags.contains(CellFlags::ITALIC),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beerminal_core::screen::Color;

    fn plain(ch: char) -> Cell {
        Cell { ch, ..Cell::BLANK }
    }

    fn red(ch: char) -> Cell {
        Cell {
            ch,
            fg: Color::Indexed(1),
            ..Cell::BLANK
        }
    }

    #[test]
    fn groups_cells_with_the_same_style() {
        let palette = Palette::default_dark();
        let cells = [plain('l'), plain('s'), plain(' '), red('x'), red('y')];
        let mut text = String::new();
        let spans = row_spans(&cells, &palette, &mut text);
        assert_eq!(text, "ls xy");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].range, 0..3);
        assert_eq!(spans[1].range, 3..5);
        assert_eq!(spans[1].style.color, palette.ansi[1]);
    }

    #[test]
    fn trailing_blanks_are_dropped_and_multibyte_ranges_are_in_bytes() {
        let palette = Palette::default_dark();
        let cells = [plain('ñ'), red('a'), plain(' '), plain(' ')];
        let mut text = String::new();
        let spans = row_spans(&cells, &palette, &mut text);
        assert_eq!(text, "ña");
        assert_eq!(spans[0].range, 0..2);
        assert_eq!(spans[1].range, 2..3);
    }

    #[test]
    fn empty_row_has_no_spans() {
        let mut text = String::from("stale");
        assert!(row_spans(&[Cell::BLANK; 4], &Palette::default_dark(), &mut text).is_empty());
        assert!(text.is_empty());
    }

    #[test]
    fn wide_spacers_are_skipped() {
        let spacer = Cell {
            flags: CellFlags::WIDE_SPACER,
            ..Cell::BLANK
        };
        let cells = [plain('日'), spacer, plain('a')];
        let mut text = String::new();
        row_spans(&cells, &Palette::default_dark(), &mut text);
        assert_eq!(text, "日a");
    }

    #[test]
    fn unusual_glyphs_are_isolated_and_later_text_keeps_its_column() {
        let spacer = Cell {
            flags: CellFlags::WIDE_SPACER,
            ..Cell::BLANK
        };
        let cells = [plain('a'), plain('🍺'), spacer, plain('b'), plain('c')];
        let mut text = String::new();
        let spans = row_spans(&cells, &Palette::default_dark(), &mut text);
        let columns: Vec<u16> = spans.iter().map(|span| span.column).collect();
        assert_eq!(columns, [0, 1, 3]);
        assert_eq!(&text[spans[2].range.clone()], "bc");
    }

    #[test]
    fn accented_latin_text_stays_in_one_run() {
        let cells: Vec<Cell> = "señal ─┤".chars().map(plain).collect();
        let mut text = String::new();
        assert_eq!(
            row_spans(&cells, &Palette::default_dark(), &mut text).len(),
            1
        );
    }
}
