//! Counts how many lines scrolled into history while output was processed.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::Term;

/// How far the content moved up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scrolled {
    Lines(usize),
    /// More than the whole history scrolled away; positions are meaningless.
    Lost,
}

/// A snapshot taken before feeding output, compared with the state after.
///
/// The emulator recycles row buffers instead of copying them, so the buffer
/// of the newest history row keeps its identity as it moves up. Finding it
/// again tells exactly how many rows were pushed into history, even when the
/// history is full and its size no longer changes.
#[derive(Debug)]
pub(crate) struct ScrollProbe {
    /// Address of the newest history row's cells; only ever compared, never read.
    newest_history_row: Option<usize>,
}

impl ScrollProbe {
    pub(crate) fn before<T>(term: &Term<T>) -> Self {
        let has_history = term.grid().history_size() > 0;
        Self {
            newest_history_row: has_history.then(|| row_identity(term, 1)),
        }
    }

    pub(crate) fn after<T>(&self, term: &Term<T>) -> Scrolled {
        let history = term.grid().history_size();
        let Some(identity) = self.newest_history_row else {
            // There was no history: everything in it now is new.
            return Scrolled::Lines(history);
        };
        (1..=history)
            .find(|depth| row_identity(term, *depth) == identity)
            .map_or(Scrolled::Lost, |depth| Scrolled::Lines(depth - 1))
    }
}

/// Identity of the history row `depth` lines above the screen (1 = newest).
fn row_identity<T>(term: &Term<T>, depth: usize) -> usize {
    let line = Line(-i32::try_from(depth).unwrap_or(i32::MAX));
    let cell: &Cell = &term.grid()[line][Column(0)];
    std::ptr::from_ref(cell) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dimensions::TermDimensions;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;
    use beerminal_core::screen::GridSize;

    const ROWS: u16 = 5;
    const HISTORY: usize = 20;

    fn term() -> Term<VoidListener> {
        let config = Config {
            scrolling_history: HISTORY,
            ..Config::default()
        };
        Term::new(
            config,
            &TermDimensions(GridSize::new(10, ROWS)),
            VoidListener,
        )
    }

    fn feed(term: &mut Term<VoidListener>, bytes: &[u8]) -> Scrolled {
        let probe = ScrollProbe::before(term);
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(term, bytes);
        probe.after(term)
    }

    #[test]
    fn output_that_fits_does_not_scroll() {
        let mut term = term();
        assert_eq!(feed(&mut term, b"a\r\nb\r\nc"), Scrolled::Lines(0));
    }

    #[test]
    fn scrolling_is_counted_while_history_grows() {
        let mut term = term();
        assert_eq!(feed(&mut term, &b"x\r\n".repeat(7)), Scrolled::Lines(3));
        assert_eq!(feed(&mut term, &b"x\r\n".repeat(4)), Scrolled::Lines(4));
    }

    #[test]
    fn scrolling_is_counted_when_history_is_full() {
        let mut term = term();
        feed(&mut term, &b"x\r\n".repeat(HISTORY + 10));
        assert_eq!(term.grid().history_size(), HISTORY);
        assert_eq!(feed(&mut term, &b"y\r\n".repeat(6)), Scrolled::Lines(6));
        assert_eq!(feed(&mut term, b"no newline"), Scrolled::Lines(0));
    }

    #[test]
    fn wrapped_lines_count_as_the_rows_they_take() {
        let mut term = term();
        feed(&mut term, &b"x\r\n".repeat(ROWS as usize - 1));
        // 25 characters on a 10-column screen take three rows: two scroll.
        assert_eq!(feed(&mut term, &b"w".repeat(25)), Scrolled::Lines(2));
    }

    #[test]
    fn scroll_regions_do_not_count_as_history_scroll() {
        let mut term = term();
        feed(&mut term, &b"x\r\n".repeat(8));
        // Restrict scrolling to rows 2-4 and scroll inside that region.
        assert_eq!(
            feed(&mut term, b"\x1b[2;4r\x1b[4;1H\n\n\n"),
            Scrolled::Lines(0)
        );
    }

    #[test]
    fn scrolling_past_the_whole_history_is_reported_as_lost() {
        let mut term = term();
        feed(&mut term, &b"x\r\n".repeat(HISTORY + 10));
        assert_eq!(
            feed(&mut term, &b"z\r\n".repeat(HISTORY + ROWS as usize + 5)),
            Scrolled::Lost
        );
    }
}
