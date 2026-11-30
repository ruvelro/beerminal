//! The emulated screen plus everything derived from the output stream.

use std::time::Instant;

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::{Config, Osc52, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use beerminal_core::block::{visible_spans, Block, BlockTracker, StreamLine};
use beerminal_core::ports::ScrollRequest;
use beerminal_core::screen::{
    CellFlags, Cursor, GridPoint, GridSize, MouseTracking, ScreenSnapshot, TerminalModes,
};
use beerminal_core::shell::{parse_mark, MarkScanner, Segment, SessionNonce};

use crate::convert;
use crate::dimensions::TermDimensions;
use crate::listener::SessionListener;
use crate::pieces::next_piece;
use crate::scroll::{ScrollProbe, Scrolled};

/// Terminal state fed by the PTY reader and read by the interface.
pub(crate) struct Emulator {
    pub(crate) term: Term<SessionListener>,
    /// Used to report shell events; the emulator holds its own copy.
    term_listener: SessionListener,
    parser: Processor,
    scanner: MarkScanner,
    blocks: BlockTracker,
    /// Present when the shell was started with integration.
    nonce: Option<SessionNonce>,
    /// Lines pushed into history since the session started.
    scrolled: i64,
    scrollback_lines: usize,
    started: Instant,
}

impl Emulator {
    pub(crate) fn new(
        size: GridSize,
        scrollback_lines: usize,
        nonce: Option<SessionNonce>,
        listener: SessionListener,
    ) -> Self {
        let config = Config {
            scrolling_history: scrollback_lines,
            // Programs must not read or write the clipboard on their own.
            osc52: Osc52::Disabled,
            ..Config::default()
        };
        Self {
            term: Term::new(config, &TermDimensions(size), listener.clone()),
            term_listener: listener,
            parser: Processor::new(),
            scanner: MarkScanner::default(),
            blocks: BlockTracker::default(),
            nonce,
            scrolled: 0,
            scrollback_lines,
            started: Instant::now(),
        }
    }

    /// Processes bytes read from the PTY: output goes to the screen, shell
    /// marks to the block tracker.
    pub(crate) fn process(&mut self, bytes: &[u8]) {
        let mut scanner = std::mem::take(&mut self.scanner);
        scanner.feed(bytes, |segment| match segment {
            Segment::Output(output) => self.advance(output),
            Segment::Mark(payload) => self.handle_mark(payload),
        });
        self.scanner = scanner;
    }

    /// When a synchronized update must be shown even if the program has not ended it.
    pub(crate) fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    pub(crate) fn stop_sync(&mut self) {
        self.parser.stop_sync(&mut self.term);
    }

    pub(crate) fn resize(&mut self, size: GridSize) {
        self.term.resize(TermDimensions(size));
        // Resizing re-wraps and moves lines; remembered positions no longer hold.
        self.blocks.invalidate_positions();
    }

    pub(crate) fn scroll_display(&mut self, request: ScrollRequest) {
        self.term.scroll_display(match request {
            ScrollRequest::Lines(lines) => Scroll::Delta(lines),
            ScrollRequest::PageUp => Scroll::PageUp,
            ScrollRequest::PageDown => Scroll::PageDown,
            ScrollRequest::Bottom => Scroll::Bottom,
        });
    }

    pub(crate) fn last_block(&self) -> Option<Block> {
        self.blocks.last().cloned()
    }

    /// Converts a visible grid position into the emulator's coordinates.
    pub(crate) fn term_point(&self, point: GridPoint) -> Point {
        let offset = i32::try_from(self.term.grid().display_offset()).unwrap_or(i32::MAX);
        let last_column = self.term.columns().saturating_sub(1);
        Point::new(
            Line(i32::from(point.row) - offset),
            Column(usize::from(point.col).min(last_column)),
        )
    }

    pub(crate) fn snapshot(&self, snapshot: &mut ScreenSnapshot) {
        let content = self.term.renderable_content();
        let size = GridSize::new(
            saturate(self.term.columns()),
            saturate(self.term.screen_lines()),
        );
        let offset = content.display_offset;
        snapshot.reset(size);

        let selection = content.selection;
        for indexed in content.display_iter {
            let Some(point) = visible_point(indexed.point.line.0, indexed.point.column.0, offset)
            else {
                continue;
            };
            let mut cell = convert::cell(indexed.cell);
            if selection.is_some_and(|range| range.contains(indexed.point)) {
                cell.flags.insert(CellFlags::SELECTED);
            }
            snapshot.set(point, cell);
        }

        let cursor = content.cursor;
        snapshot.cursor = convert::cursor_shape(cursor.shape).and_then(|shape| {
            let point = visible_point(cursor.point.line.0, cursor.point.column.0, offset)?;
            (point.row < size.rows).then_some(Cursor { point, shape })
        });
        snapshot.modes = modes(content.mode);
        if !self.in_alternate_screen() {
            let top = StreamLine(self.scrolled - i64::try_from(offset).unwrap_or(0));
            snapshot.block_spans = visible_spans(self.blocks.blocks(), top, size.rows);
        }
    }

    fn in_alternate_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    /// Feeds output to the emulator in pieces, counting what scrolls away.
    fn advance(&mut self, mut output: &[u8]) {
        let max_piece = self.max_piece_len();
        while !output.is_empty() {
            let (piece, rest) = output.split_at(next_piece(output, max_piece));
            output = rest;

            let probe = (!self.in_alternate_screen()).then(|| ScrollProbe::before(&self.term));
            self.parser.advance(&mut self.term, piece);
            // The alternate screen has no history: only the primary one scrolls.
            let Some(probe) = probe.filter(|_| !self.in_alternate_screen()) else {
                continue;
            };
            match probe.after(&self.term) {
                Scrolled::Lines(lines) => self.scrolled += i64::try_from(lines).unwrap_or(0),
                Scrolled::Lost => self.blocks.invalidate_positions(),
            }
        }
    }

    /// The largest piece that cannot scroll more than the history holds, which
    /// is what keeps [`ScrollProbe`] exact: a scrolled row costs at least one
    /// byte, or a quarter of a screen per four-byte scroll sequence.
    fn max_piece_len(&self) -> usize {
        let rows = self.term.screen_lines().max(1);
        (4 * self.scrollback_lines / rows).clamp(4, 4096)
    }

    fn handle_mark(&mut self, payload: &[u8]) {
        let Some(mark) = self
            .nonce
            .as_ref()
            .and_then(|nonce| parse_mark(payload, nonce))
        else {
            return;
        };
        let line = StreamLine(self.scrolled + i64::from(self.term.grid().cursor.point.line.0));
        for event in self.blocks.handle(mark, line, self.started.elapsed()) {
            self.term_listener.notify_shell(event);
        }
        // Without history there is nothing to anchor positions to.
        if self.scrollback_lines == 0 || self.in_alternate_screen() {
            self.blocks.invalidate_positions();
        }
    }
}

/// Maps an emulator position (negative lines are scrollback) to the visible grid.
fn visible_point(line: i32, column: usize, display_offset: usize) -> Option<GridPoint> {
    let row = i64::from(line) + i64::try_from(display_offset).ok()?;
    Some(GridPoint {
        col: u16::try_from(column).ok()?,
        row: u16::try_from(row).ok()?,
    })
}

fn modes(mode: TermMode) -> TerminalModes {
    TerminalModes {
        application_cursor: mode.contains(TermMode::APP_CURSOR),
        bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
        alternate_screen: mode.contains(TermMode::ALT_SCREEN),
        mouse: mouse_tracking(mode),
        sgr_mouse: mode.contains(TermMode::SGR_MOUSE),
        focus_events: mode.contains(TermMode::FOCUS_IN_OUT),
        alternate_scroll: mode.contains(TermMode::ALTERNATE_SCROLL),
    }
}

fn mouse_tracking(mode: TermMode) -> MouseTracking {
    if mode.contains(TermMode::MOUSE_MOTION) {
        MouseTracking::Motion
    } else if mode.contains(TermMode::MOUSE_DRAG) {
        MouseTracking::Drag
    } else if mode.contains(TermMode::MOUSE_REPORT_CLICK) {
        MouseTracking::Click
    } else {
        MouseTracking::Off
    }
}

fn saturate(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollback_lines_shift_into_view() {
        assert_eq!(visible_point(-3, 4, 3), Some(GridPoint { col: 4, row: 0 }));
        assert_eq!(visible_point(0, 0, 0), Some(GridPoint { col: 0, row: 0 }));
    }

    #[test]
    fn lines_above_the_view_are_dropped() {
        assert_eq!(visible_point(-4, 0, 3), None);
    }
}
