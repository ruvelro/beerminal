//! The emulated screen plus everything derived from the output stream.

use std::time::{Duration, Instant};

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Osc52, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use beerminal_core::block::{visible_spans, Block, BlockTracker, StreamLine};
use beerminal_core::ports::ScrollRequest;
use beerminal_core::screen::{
    CellFlags, Cursor, GridPoint, GridSize, MouseTracking, ScreenSnapshot, TerminalModes,
};
use beerminal_core::shell::{
    parse_mark, MarkScanner, Segment, SessionNonce, ShellContext, ShellEvent, ShellMark, ShellScope,
};

use crate::convert;
use crate::dimensions::TermDimensions;
use crate::listener::SessionListener;
use crate::pieces::next_piece;
use crate::scroll::{ScrollProbe, Scrolled};

/// Block ids of each remote shell start this far apart, so they never clash
/// with the local shell's or with each other's.
const REMOTE_ID_SPACING: u64 = 1 << 32;

/// How long the local shell waits for the answer to its request to integrate
/// a remote one. It gives up at 120 seconds and connects; anything typed to
/// it after that would land in the connection, in front of the server.
const REMOTE_ANSWER_WINDOW: Duration = Duration::from_secs(100);

/// Empty rows left around the output of each command, to set it apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockSpacing {
    /// Between the command line and what it prints.
    pub before_output: u16,
    /// Between the output and the next prompt.
    pub after_output: u16,
}

impl BlockSpacing {
    pub const NONE: Self = Self { before_output: 0, after_output: 0 };
}

/// The bytes that move the cursor down `rows` rows.
fn empty_rows(rows: u16) -> Vec<u8> {
    vec![b'\n'; usize::from(rows)]
}

/// A shell at the other end of a connection opened from the local shell.
struct RemoteShell {
    /// The secret given to that shell alone; the local one stays private.
    nonce: SessionNonce,
    /// What the user typed to reach it.
    destination: String,
    blocks: BlockTracker,
}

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
    /// Remote shells reached from the command the local shell is running.
    remotes: Vec<RemoteShell>,
    /// Destination the local shell asked to integrate, awaiting an answer,
    /// and when it asked.
    pending_remote: Option<(String, Instant)>,
    remotes_opened: u64,
    /// Lines pushed into history since the session started.
    scrolled: i64,
    scrollback_lines: usize,
    block_spacing: BlockSpacing,
    started: Instant,
}

impl Emulator {
    pub(crate) fn new(
        size: GridSize,
        scrollback_lines: usize,
        block_spacing: BlockSpacing,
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
            remotes: Vec::new(),
            pending_remote: None,
            remotes_opened: 0,
            scrolled: 0,
            scrollback_lines,
            block_spacing,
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
        self.invalidate_positions();
    }

    pub(crate) fn scroll_display(&mut self, request: ScrollRequest) {
        self.term.scroll_display(match request {
            ScrollRequest::Lines(lines) => Scroll::Delta(lines),
            ScrollRequest::PageUp => Scroll::PageUp,
            ScrollRequest::PageDown => Scroll::PageDown,
            ScrollRequest::Bottom => Scroll::Bottom,
        });
    }

    /// The block most recently started, in the local shell or a remote one.
    pub(crate) fn last_block(&self) -> Option<Block> {
        self.trackers().filter_map(BlockTracker::last).max_by_key(|block| block.started_at).cloned()
    }

    /// The text of the output of block `id`, or `None` if the block is
    /// unknown or its position was lost. Lines that scrolled out of the
    /// history are simply missing from the start.
    pub(crate) fn block_output(&self, id: u64) -> Option<String> {
        let extent =
            self.trackers().flat_map(BlockTracker::blocks).find(|block| block.id == id)?.extent?;
        let grid = self.term.grid();
        let oldest = -i64::try_from(grid.history_size()).unwrap_or(0);
        let bottom = i64::try_from(self.term.screen_lines()).unwrap_or(0);
        let first = (extent.output_start.0 - self.scrolled).max(oldest);
        let end = extent.end.map_or(bottom, |end| end.0 - self.scrolled).min(bottom);
        let mut output = String::new();
        for line in first..end {
            let row = &grid[Line(i32::try_from(line).ok()?)];
            // The second cell of a wide character holds nothing of its own.
            let text: String = (0..self.term.columns())
                .map(|column| &row[Column(column)])
                .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
                .map(|cell| cell.c)
                .collect();
            // A line too long for the window goes on in the next row: it is
            // one line of text, not two.
            let wrapped = self
                .term
                .columns()
                .checked_sub(1)
                .is_some_and(|last| row[Column(last)].flags.contains(Flags::WRAPLINE));
            if wrapped {
                output.push_str(&text);
            } else {
                output.push_str(text.trim_end());
                output.push('\n');
            }
        }
        Some(output)
    }

    /// Accepts the pending request: marks signed with `nonce` will be taken
    /// as coming from the remote shell. Returns `false` if nothing was
    /// pending or the shell has stopped waiting, and then nothing must be
    /// typed to it.
    pub(crate) fn accept_remote(&mut self, nonce: SessionNonce) -> bool {
        let Some(destination) = self.take_pending_remote() else { return false };
        self.remotes_opened += 1;
        let blocks = BlockTracker::numbered_from(self.remotes_opened * REMOTE_ID_SPACING);
        self.remotes.push(RemoteShell { nonce, destination, blocks });
        true
    }

    /// Declines the pending request. Returns `false` if nothing was pending
    /// or the shell has stopped waiting.
    pub(crate) fn reject_remote(&mut self) -> bool {
        self.take_pending_remote().is_some()
    }

    /// The destination still waiting for an answer, which stops being pending.
    fn take_pending_remote(&mut self) -> Option<String> {
        let (destination, asked) = self.pending_remote.take()?;
        (asked.elapsed() < REMOTE_ANSWER_WINDOW).then_some(destination)
    }

    fn trackers(&self) -> impl Iterator<Item = &BlockTracker> {
        std::iter::once(&self.blocks).chain(self.remotes.iter().map(|remote| &remote.blocks))
    }

    fn invalidate_positions(&mut self) {
        self.blocks.invalidate_positions();
        for remote in &mut self.remotes {
            remote.blocks.invalidate_positions();
        }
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
        let size = GridSize::new(saturate(self.term.columns()), saturate(self.term.screen_lines()));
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
            // Remote blocks are listed last so they draw over the local
            // command (the connection) that contains them.
            snapshot.block_spans = self
                .trackers()
                .flat_map(|tracker| visible_spans(tracker.blocks(), top, size.rows))
                .collect();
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
                Scrolled::Lost => self.invalidate_positions(),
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
        let Some((origin, mark)) = self.identify(payload) else {
            return;
        };
        let spacing =
            if self.in_alternate_screen() { BlockSpacing::NONE } else { self.block_spacing };
        if spacing.before_output > 0 && matches!(mark, ShellMark::CommandStart { .. }) {
            // Empty rows between the command line and what it prints.
            self.advance(b"\r");
            self.advance(&empty_rows(spacing.before_output));
        }
        let closes_output = spacing.after_output > 0
            && matches!(mark, ShellMark::CommandEnd { .. })
            && self.printed_whole_lines();
        let line = self.cursor_line();
        let at = self.started.elapsed();
        let events = match origin {
            None => self.handle_local(mark, line, at),
            Some(remote) => self.handle_remote(remote, mark, line, at),
        };
        if closes_output {
            // And between the output and the next prompt.
            self.advance(&empty_rows(spacing.after_output));
        }
        // Without history there is nothing to anchor positions to.
        if self.scrollback_lines == 0 || self.in_alternate_screen() {
            self.invalidate_positions();
        }
        for event in events {
            self.term_listener.notify_shell(event);
        }
    }

    /// Whose mark `payload` is: the local shell's (`None`) or that of the
    /// open remote shell at the given position. Marks signed by nobody known
    /// are dropped.
    fn identify(&self, payload: &[u8]) -> Option<(Option<usize>, ShellMark)> {
        if let Some(mark) = self.nonce.as_ref().and_then(|nonce| parse_mark(payload, nonce)) {
            return Some((None, mark));
        }
        self.remotes.iter().enumerate().find_map(|(index, remote)| {
            parse_mark(payload, &remote.nonce).map(|mark| (Some(index), mark))
        })
    }

    fn cursor_line(&self) -> StreamLine {
        StreamLine(self.scrolled + i64::from(self.term.grid().cursor.point.line.0))
    }

    /// Whether the command running printed something and left the cursor at
    /// the start of a line. Otherwise no row is added after it: there is
    /// nothing to set apart, or the shell is about to end the line itself.
    fn printed_whole_lines(&self) -> bool {
        let output_start = self
            .trackers()
            .filter_map(BlockTracker::last)
            .filter(|block| block.exit_code.is_none())
            .filter_map(|block| block.extent.map(|extent| extent.output_start))
            .max();
        let at_line_start = self.term.grid().cursor.point.column.0 == 0;
        at_line_start && output_start.is_some_and(|start| self.cursor_line() > start)
    }

    fn handle_local(&mut self, mark: ShellMark, line: StreamLine, at: Duration) -> Vec<ShellEvent> {
        if let ShellMark::RemoteRequest { destination } = &mark {
            self.pending_remote = Some((destination.clone(), Instant::now()));
        }
        let events = self.blocks.handle(mark, line, at);
        if !self.blocks.is_running() {
            // The command that held the connections is over: their secrets die with it.
            self.remotes.clear();
            self.pending_remote = None;
        }
        events
    }

    /// Handles a mark of the open remote shell at position `index`.
    fn handle_remote(
        &mut self,
        index: usize,
        mark: ShellMark,
        line: StreamLine,
        at: Duration,
    ) -> Vec<ShellEvent> {
        let Some(remote) = self.remotes.get_mut(index) else {
            return Vec::new();
        };
        let mark = match mark {
            // A remote shell cannot open further integrated connections.
            ShellMark::RemoteRequest { .. } => return Vec::new(),
            // The terminal, not the shell, says that this context is remote.
            ShellMark::Context(context) => ShellMark::Context(ShellContext {
                scope: ShellScope::Remote,
                destination: Some(remote.destination.clone()),
                ..context
            }),
            other => other,
        };
        remote.blocks.handle(mark, line, at)
    }
}

/// Maps an emulator position (negative lines are scrollback) to the visible grid.
fn visible_point(line: i32, column: usize, display_offset: usize) -> Option<GridPoint> {
    let row = i64::from(line) + i64::try_from(display_offset).ok()?;
    Some(GridPoint { col: u16::try_from(column).ok()?, row: u16::try_from(row).ok()? })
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
#[path = "emulator_tests.rs"]
mod tests;
