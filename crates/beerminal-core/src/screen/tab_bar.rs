//! The row of tabs shown above the terminal when there is more than one.

use std::ops::Range;

use super::cell::{Cell, CellFlags};
use super::color::Color;
use super::geometry::GridPoint;
use super::snapshot::ScreenSnapshot;

const MAX_TITLE_CHARS: usize = 24;

/// What the bar shows for one tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabLabel {
    pub title: String,
    pub active: bool,
    /// Something happened in this tab while it was not being looked at.
    pub attention: bool,
}

/// A drawn tab bar: its cells and the columns each tab occupies, for clicks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabBar {
    pub cells: Vec<Cell>,
    pub columns: Vec<Range<u16>>,
}

impl TabBar {
    /// Draws `tabs` into a row `cols` wide. Tabs that do not fit are cut off.
    #[must_use]
    pub fn draw(tabs: &[TabLabel], cols: u16) -> Self {
        let mut cells = vec![muted(' '); usize::from(cols)];
        let mut columns = Vec::with_capacity(tabs.len());
        let mut column = 0usize;
        for (index, tab) in tabs.iter().enumerate() {
            let title: String =
                tab.title.chars().filter(|ch| !ch.is_control()).take(MAX_TITLE_CHARS).collect();
            let marker = if tab.attention { '•' } else { ' ' };
            let label = format!(" {}{marker}{title} ", index + 1);
            let start = column;
            for ch in label.chars() {
                if let Some(cell) = cells.get_mut(column) {
                    *cell = if tab.active { active(ch) } else { muted(ch) };
                }
                column += 1;
            }
            let end = column.min(usize::from(cols));
            columns.push(saturate(start.min(end))..saturate(end));
            column += 1;
        }
        Self { cells, columns }
    }

    /// The index of the tab drawn at `column`, if any.
    #[must_use]
    pub fn tab_at(&self, column: u16) -> Option<usize> {
        self.columns.iter().position(|range| range.contains(&column))
    }
}

impl ScreenSnapshot {
    /// Fills `out` with `header` as its first row followed by this snapshot,
    /// shifting the cursor and the command blocks down by one row.
    pub fn below_header(&self, header: &[Cell], out: &mut ScreenSnapshot) {
        let size = self.size();
        out.reset(super::geometry::GridSize::new(size.cols, size.rows.saturating_add(1)));
        for (col, cell) in (0..size.cols).zip(header) {
            out.set(GridPoint { col, row: 0 }, *cell);
        }
        for row in 0..size.rows {
            for (col, cell) in (0..size.cols).zip(self.row(row)) {
                out.set(GridPoint { col, row: row + 1 }, *cell);
            }
        }
        out.modes = self.modes;
        out.cursor = self.cursor.map(|mut cursor| {
            cursor.point.row += 1;
            cursor
        });
        out.block_spans = self
            .block_spans
            .iter()
            .map(|span| {
                let mut span = *span;
                span.first_row += 1;
                span.last_row += 1;
                span
            })
            .collect();
    }
}

fn active(ch: char) -> Cell {
    let mut flags = CellFlags::INVERSE;
    flags.insert(CellFlags::BOLD);
    Cell { ch, flags, ..Cell::BLANK }
}

fn muted(ch: char) -> Cell {
    Cell { ch, fg: Color::Indexed(8), ..Cell::BLANK }
}

fn saturate(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockSpan, BlockStatus};
    use crate::screen::{Cursor, CursorShape, GridSize};

    fn label(title: &str, active: bool) -> TabLabel {
        TabLabel { title: title.to_owned(), active, attention: false }
    }

    fn text(bar: &TabBar) -> String {
        bar.cells.iter().map(|cell| cell.ch).collect()
    }

    #[test]
    fn tabs_are_numbered_and_the_active_one_stands_out() {
        let bar = TabBar::draw(&[label("zsh", false), label("ssh web", true)], 30);
        assert!(text(&bar).starts_with(" 1 zsh   2 ssh web "), "{:?}", text(&bar));
        assert!(!bar.cells[1].flags.contains(CellFlags::INVERSE));
        assert!(bar.cells[10].flags.contains(CellFlags::INVERSE));
    }

    #[test]
    fn clicks_map_to_tabs() {
        let bar = TabBar::draw(&[label("uno", false), label("dos", true)], 30);
        assert_eq!(bar.tab_at(2), Some(0));
        assert_eq!(bar.tab_at(10), Some(1));
        assert_eq!(bar.tab_at(7), None, "the gap between tabs");
        assert_eq!(bar.tab_at(29), None);
    }

    #[test]
    fn long_titles_and_narrow_windows_are_handled() {
        let long = "x".repeat(100);
        let bar = TabBar::draw(&[label(&long, true), label("b", false), label("c", false)], 20);
        assert_eq!(bar.cells.len(), 20);
        assert_eq!(bar.columns.len(), 3);
        assert_eq!(bar.columns[1], 20..20, "a tab that does not fit has no clickable area");
        let attention = TabLabel { attention: true, ..label("build", false) };
        assert!(text(&TabBar::draw(&[attention], 20)).contains("1•build"));
        let unsafe_title = TabBar::draw(&[label("a\x1b[0mb", true)], 20);
        assert!(text(&unsafe_title).contains("a[0mb"));
    }

    #[test]
    fn the_terminal_is_placed_under_the_header() {
        let mut snapshot = ScreenSnapshot::new(GridSize::new(4, 2));
        let origin = GridPoint { col: 0, row: 0 };
        snapshot.set(origin, Cell { ch: 'x', ..Cell::BLANK });
        snapshot.cursor =
            Some(Cursor { point: GridPoint { col: 1, row: 1 }, shape: CursorShape::Block });
        snapshot.block_spans =
            vec![BlockSpan { first_row: 0, last_row: 1, status: BlockStatus::Failed }];
        let header = vec![Cell { ch: 'T', ..Cell::BLANK }; 4];
        let mut frame = ScreenSnapshot::new(GridSize::new(2, 1));
        snapshot.below_header(&header, &mut frame);

        assert_eq!(frame.size(), GridSize { cols: 4, rows: 3 });
        assert_eq!(frame.row(0)[0].ch, 'T');
        assert_eq!(frame.row(1)[0].ch, 'x');
        assert_eq!(frame.cursor.unwrap().point, GridPoint { col: 1, row: 2 });
        assert_eq!((frame.block_spans[0].first_row, frame.block_spans[0].last_row), (1, 2));
    }
}
