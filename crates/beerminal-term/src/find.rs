//! Searching the emulated screen and its scrollback for text.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Boundary, Column, Direction, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::search::RegexSearch;
use beerminal_core::ports::FindDirection;

use crate::emulator::Emulator;

impl Emulator {
    /// Selects the next occurrence of `text` in `direction` and brings it
    /// into view. Returns whether there is one.
    pub(crate) fn find(&mut self, text: &str, direction: FindDirection) -> bool {
        if text.is_empty() {
            return false;
        }
        let Ok(mut regex) = RegexSearch::new(&literal_pattern(text)) else {
            return false;
        };
        let term = &self.term;
        let selected = term.selection.as_ref().and_then(|selection| selection.to_range(term));
        let display_offset = term.grid().display_offset() as i32;
        // Continue from the current match; otherwise from the edge of the
        // screen the search moves away from.
        let (origin, towards) = match direction {
            FindDirection::Older => {
                let bottom = Point::new(
                    Line(term.screen_lines() as i32 - 1 - display_offset),
                    Column(term.columns().saturating_sub(1)),
                );
                let from =
                    selected.map_or(bottom, |range| range.start.sub(term, Boundary::None, 1));
                (from, Direction::Left)
            }
            FindDirection::Newer => {
                let top = Point::new(Line(-display_offset), Column(0));
                let from = selected.map_or(top, |range| range.start.add(term, Boundary::None, 1));
                (from, Direction::Right)
            }
        };
        let Some(found) = term.search_next(&mut regex, origin, towards, Side::Left, None) else {
            return false;
        };
        let mut selection = Selection::new(SelectionType::Simple, *found.start(), Side::Left);
        selection.update(*found.end(), Side::Right);
        self.term.selection = Some(selection);
        self.term.scroll_to_point(*found.start());
        true
    }
}

/// A regular expression that matches exactly `text`.
fn literal_pattern(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if !ch.is_alphanumeric() && !ch.is_whitespace() && ch.is_ascii() {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern
}
