//! The row at the bottom of the window: pieces of information and buttons,
//! placed so that the least important ones give way when it is narrow.

use std::ops::Range;

use super::cell::{Cell, CellFlags};
use super::color::{Color, Rgb};

const ELLIPSIS: char = '…';
/// Blank columns between two pieces.
const GAP: usize = 1;

/// Where a piece goes in the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSide {
    Left,
    Center,
    Right,
}

/// One piece of the row: a short text with its colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSegment<H> {
    pub text: String,
    pub fg: Rgb,
    /// `None` for the bar's own background.
    pub bg: Option<Rgb>,
    pub bold: bool,
    pub side: StatusSide,
    /// Pieces with a higher number give way first when the row is too
    /// narrow; the one with the lowest number is shortened instead.
    pub drop_order: u8,
    /// What a click on it means, if anything.
    pub hit: Option<H>,
}

/// A drawn status bar: its cells and where each clickable piece is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBar<H> {
    pub cells: Vec<Cell>,
    spots: Vec<(Range<u16>, H)>,
}

impl<H: Clone> StatusBar<H> {
    /// Draws `segments` into a row `cols` wide over the background `bar`.
    /// Left pieces start at the left edge, right ones end at the right edge
    /// and center ones sit in the middle of what is left between them.
    #[must_use]
    pub fn draw(segments: &[StatusSegment<H>], cols: u16, bar: Rgb) -> Self {
        let total = usize::from(cols);
        let mut cells = vec![Cell { bg: Color::Rgb(bar), ..Cell::BLANK }; total];
        let mut spots = Vec::new();
        let shown = fitting(segments, total);

        let width = |side: StatusSide| -> usize {
            let pieces: Vec<usize> = shown
                .iter()
                .filter(|(segment, _)| segment.side == side)
                .map(|(_, text)| text.chars().count())
                .collect();
            pieces.iter().sum::<usize>() + GAP * pieces.len().saturating_sub(1)
        };
        let (left, center, right) =
            (width(StatusSide::Left), width(StatusSide::Center), width(StatusSide::Right));
        let free = total.saturating_sub(left + right);
        let starts = [
            (StatusSide::Left, 0),
            (StatusSide::Center, left + free.saturating_sub(center) / 2),
            (StatusSide::Right, total.saturating_sub(right)),
        ];
        for (side, start) in starts {
            let mut column = start;
            for (segment, text) in shown.iter().filter(|(segment, _)| segment.side == side) {
                let begin = column;
                for ch in text.chars() {
                    if let Some(cell) = cells.get_mut(column) {
                        *cell = segment_cell(ch, segment, bar);
                    }
                    column += 1;
                }
                if let Some(hit) = &segment.hit {
                    spots.push((
                        saturate(begin.min(total))..saturate(column.min(total)),
                        hit.clone(),
                    ));
                }
                column += GAP;
            }
        }
        Self { cells, spots }
    }

    /// What a click at `column` means, if anything.
    #[must_use]
    pub fn hit(&self, column: u16) -> Option<H> {
        self.spots.iter().find(|(range, _)| range.contains(&column)).map(|(_, hit)| hit.clone())
    }
}

/// The pieces that fit in `total` columns, each with the text it shows
/// (padded with a blank on each side, and shortened if it is the last one
/// standing and still does not fit). In their original order.
fn fitting<H>(segments: &[StatusSegment<H>], total: usize) -> Vec<(&StatusSegment<H>, String)> {
    let mut kept: Vec<(&StatusSegment<H>, String)> = segments
        .iter()
        .filter(|segment| !segment.text.is_empty())
        .map(|segment| (segment, padded(&segment.text)))
        .collect();
    let needed = |kept: &[(&StatusSegment<H>, String)]| {
        kept.iter().map(|(_, text)| text.chars().count()).sum::<usize>()
            + GAP * kept.len().saturating_sub(1)
    };
    while needed(&kept) > total && kept.len() > 1 {
        let Some(weakest) = kept
            .iter()
            .enumerate()
            .max_by_key(|(index, (segment, _))| (segment.drop_order, *index))
            .map(|(index, _)| index)
        else {
            break;
        };
        kept.remove(weakest);
    }
    if let Some((_, text)) = kept.first_mut() {
        if text.chars().count() > total {
            *text = shortened(text, total);
        }
    }
    kept
}

fn padded(text: &str) -> String {
    let clean: String = text.chars().filter(|ch| !ch.is_control()).collect();
    format!(" {clean} ")
}

fn shortened(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let mut short: String = text.chars().take(width - 1).collect();
    short.push(ELLIPSIS);
    short
}

fn segment_cell<H>(ch: char, segment: &StatusSegment<H>, bar: Rgb) -> Cell {
    Cell {
        ch,
        fg: Color::Rgb(segment.fg),
        bg: Color::Rgb(segment.bg.unwrap_or(bar)),
        flags: if segment.bold { CellFlags::BOLD } else { CellFlags::NONE },
    }
}

fn saturate(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Rgb = Rgb::new(30, 30, 30);
    const FG: Rgb = Rgb::new(200, 200, 200);

    fn segment(text: &str, side: StatusSide, drop_order: u8, hit: Option<u8>) -> StatusSegment<u8> {
        StatusSegment {
            text: text.to_owned(),
            fg: FG,
            bg: None,
            bold: false,
            side,
            drop_order,
            hit,
        }
    }

    fn row(bar: &StatusBar<u8>) -> String {
        bar.cells.iter().map(|cell| cell.ch).collect()
    }

    fn sample() -> Vec<StatusSegment<u8>> {
        vec![
            segment("IA lista", StatusSide::Left, 0, Some(1)),
            segment("⌘F buscar", StatusSide::Center, 3, Some(2)),
            segment("✓ 0,3 s", StatusSide::Right, 1, None),
            segment("main", StatusSide::Right, 2, None),
        ]
    }

    #[test]
    fn pieces_go_left_center_and_right() {
        let bar = StatusBar::draw(&sample(), 50, BAR);
        assert_eq!(row(&bar), " IA lista        ⌘F buscar         ✓ 0,3 s   main ");
        assert_eq!(bar.cells.len(), 50);
        assert_eq!(bar.hit(1), Some(1));
        assert_eq!(bar.hit(16), Some(2));
        assert_eq!(bar.hit(40), None, "the result is not a button");
        assert_eq!(bar.hit(12), None, "between pieces");
    }

    #[test]
    fn the_least_important_pieces_give_way_first() {
        let bar = StatusBar::draw(&sample(), 28, BAR);
        assert_eq!(row(&bar), " IA lista    ✓ 0,3 s   main ");
        let bar = StatusBar::draw(&sample(), 20, BAR);
        assert_eq!(row(&bar).trim_end(), " IA lista   ✓ 0,3 s");
        let bar = StatusBar::draw(&sample(), 6, BAR);
        assert_eq!(row(&bar), " IA l…", "the last piece left is shortened");
    }

    #[test]
    fn empty_pieces_take_no_room_and_control_characters_are_dropped() {
        let segments = vec![
            segment("", StatusSide::Left, 0, Some(1)),
            segment("a\u{1b}b", StatusSide::Right, 1, None),
        ];
        let bar = StatusBar::draw(&segments, 6, BAR);
        assert_eq!(row(&bar), "   ab ");
        assert_eq!(bar.hit(0), None);
    }
}
