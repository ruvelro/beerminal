//! The row of tabs shown above the terminal when there is more than one.

use std::ops::Range;

use super::cell::{Cell, CellFlags};
use super::color::{Color, Rgb};
use super::geometry::GridPoint;
use super::snapshot::ScreenSnapshot;

/// Tabs are all this wide unless the window is too narrow for that.
const MAX_TAB_WIDTH: usize = 24;
const MIN_TAB_WIDTH: usize = 7;
/// The button that opens a tab, at the left end of the bar.
const NEW_TAB_BUTTON: &str = " + ";
const CLOSE_MARK: char = '×';
const ELLIPSIS: char = '…';
const ATTENTION_MARK: char = '•';

/// The colors of the bar, derived from the theme by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabBarStyle {
    /// Background of the bar and of the tabs that are not shown.
    pub bar: Rgb,
    /// Text of the tabs that are not shown.
    pub muted: Rgb,
    /// Marks the tab where something happened.
    pub accent: Rgb,
}

/// What the bar shows for one tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabLabel {
    pub title: String,
    pub active: bool,
    /// Something happened in this tab while it was not being looked at.
    pub attention: bool,
}

/// What is under a position of the tab bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabBarHit {
    /// The button that opens a new tab.
    NewTab,
    /// The tab with this index, counting from the left.
    Tab(usize),
    /// The close mark of the tab with this index.
    Close(usize),
}

/// A drawn tab bar: its cells and the columns each tab occupies, for clicks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabBar {
    pub cells: Vec<Cell>,
    pub columns: Vec<Range<u16>>,
}

impl TabBar {
    /// Draws `tabs` into a row `cols` wide: the new-tab button and then the
    /// tabs, all the same width. Tabs that do not fit are cut off.
    #[must_use]
    pub fn draw(tabs: &[TabLabel], cols: u16, style: &TabBarStyle) -> Self {
        let total = usize::from(cols);
        let mut cells = vec![muted(' ', style); total];
        for (cell, ch) in cells.iter_mut().zip(NEW_TAB_BUTTON.chars()) {
            *cell = Cell { ch, flags: CellFlags::BOLD, bg: Color::Rgb(style.bar), ..Cell::BLANK };
        }
        let room = total.saturating_sub(NEW_TAB_BUTTON.len());
        let width = (room / tabs.len().max(1)).clamp(MIN_TAB_WIDTH, MAX_TAB_WIDTH);
        let mut columns = Vec::with_capacity(tabs.len());
        for (index, tab) in tabs.iter().enumerate() {
            let start = NEW_TAB_BUTTON.len() + index * width;
            for (offset, ch) in tab_text(index, tab, width).chars().enumerate() {
                if let Some(cell) = cells.get_mut(start + offset) {
                    *cell = if tab.active { active(ch) } else { muted(ch, style) };
                    if ch == ATTENTION_MARK {
                        cell.fg = Color::Rgb(style.accent);
                    }
                }
            }
            columns.push(saturate(start.min(total))..saturate((start + width).min(total)));
        }
        Self { cells, columns }
    }

    /// What is drawn at `column`, if anything.
    #[must_use]
    pub fn hit(&self, column: u16) -> Option<TabBarHit> {
        if usize::from(column) < NEW_TAB_BUTTON.len() {
            return Some(TabBarHit::NewTab);
        }
        let index = self.columns.iter().position(|range| range.contains(&column))?;
        let range = self.columns.get(index)?;
        // The mark and the blank on each side of it close the tab.
        let on_close = column + 3 >= range.end && range.len() >= MIN_TAB_WIDTH;
        Some(if on_close { TabBarHit::Close(index) } else { TabBarHit::Tab(index) })
    }
}

/// The text of one tab, exactly `width` characters: number, attention
/// mark, title (shortened if needed) and close mark.
fn tab_text(index: usize, tab: &TabLabel, width: usize) -> String {
    let marker = if tab.attention { ATTENTION_MARK } else { ' ' };
    let prefix = format!(" {}{marker}", index + 1);
    let room = width.saturating_sub(prefix.chars().count() + 3);
    let title: Vec<char> = tab.title.chars().filter(|ch| !ch.is_control()).collect();
    let shown: String = if title.len() > room {
        title.iter().take(room.saturating_sub(1)).chain([&ELLIPSIS]).take(room).collect()
    } else {
        title.into_iter().collect()
    };
    let body = format!("{prefix}{shown}");
    let padding = width.saturating_sub(body.chars().count() + 3);
    format!("{body}{} {CLOSE_MARK} ", " ".repeat(padding))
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

/// The shown tab has the terminal's own colors, so it reads as part of it.
fn active(ch: char) -> Cell {
    Cell { ch, flags: CellFlags::BOLD, ..Cell::BLANK }
}

fn muted(ch: char, style: &TabBarStyle) -> Cell {
    Cell { ch, fg: Color::Rgb(style.muted), bg: Color::Rgb(style.bar), ..Cell::BLANK }
}

fn saturate(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockSpan, BlockStatus};
    use crate::screen::{Cursor, CursorShape, GridSize};

    const STYLE: TabBarStyle = TabBarStyle {
        bar: Rgb::new(40, 40, 40),
        muted: Rgb::new(120, 120, 120),
        accent: Rgb::new(250, 180, 0),
    };

    fn label(title: &str, active: bool) -> TabLabel {
        TabLabel { title: title.to_owned(), active, attention: false }
    }

    fn text(bar: &TabBar) -> String {
        bar.cells.iter().map(|cell| cell.ch).collect()
    }

    #[test]
    fn the_bar_has_a_button_and_equal_tabs_with_a_close_mark() {
        let bar = TabBar::draw(&[label("zsh", false), label("ssh web", true)], 60, &STYLE);
        let drawn = text(&bar);
        assert!(drawn.starts_with(" +  1 zsh"), "{drawn:?}");
        assert_eq!(bar.columns, [3..27, 27..51], "same width for every tab");
        assert_eq!(bar.cells[25].ch, '×');
        assert_eq!(bar.cells[49].ch, '×');
        assert_eq!(bar.cells[5].bg, Color::Rgb(STYLE.bar));
        assert_eq!(bar.cells[30].bg, Color::Background, "the shown tab looks like the terminal");
        assert_eq!(bar.cells[50].bg, Color::Background, "to its last column");
        assert_eq!(bar.cells[55].bg, Color::Rgb(STYLE.bar), "the rest of the bar");
    }

    #[test]
    fn clicks_map_to_the_button_the_tabs_and_their_close_marks() {
        let bar = TabBar::draw(&[label("uno", false), label("dos", true)], 60, &STYLE);
        assert_eq!(bar.hit(0), Some(TabBarHit::NewTab));
        assert_eq!(bar.hit(2), Some(TabBarHit::NewTab));
        assert_eq!(bar.hit(3), Some(TabBarHit::Tab(0)));
        assert_eq!(bar.hit(23), Some(TabBarHit::Tab(0)));
        assert_eq!(bar.hit(24), Some(TabBarHit::Close(0)));
        assert_eq!(bar.hit(26), Some(TabBarHit::Close(0)));
        assert_eq!(bar.hit(27), Some(TabBarHit::Tab(1)));
        assert_eq!(bar.hit(49), Some(TabBarHit::Close(1)));
        assert_eq!(bar.hit(55), None, "past the last tab");
    }

    #[test]
    fn many_tabs_shrink_and_long_titles_are_shortened() {
        let long = "x".repeat(100);
        let tabs = [label(&long, true), label("b", false), label("c", false)];
        let bar = TabBar::draw(&tabs, 33, &STYLE);
        assert_eq!(bar.cells.len(), 33);
        assert_eq!(bar.columns, [3..13, 13..23, 23..33]);
        assert!(text(&bar).starts_with(" +  1 xxx… ×  2 b"), "{:?}", text(&bar));

        let narrow = TabBar::draw(&tabs, 12, &STYLE);
        assert_eq!(narrow.columns[1], 10..12, "cut at the edge of the window");
        assert_eq!(narrow.columns[2], 12..12, "a tab that does not fit has no clickable area");
        assert_eq!(
            narrow.hit(11),
            Some(TabBarHit::Tab(1)),
            "a cut tab cannot be closed by mistake"
        );

        let attention = TabLabel { attention: true, ..label("build", false) };
        assert!(text(&TabBar::draw(&[attention], 40, &STYLE)).contains("1•build"));
        let unsafe_title = TabBar::draw(&[label("a\x1b[0mb", true)], 40, &STYLE);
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
