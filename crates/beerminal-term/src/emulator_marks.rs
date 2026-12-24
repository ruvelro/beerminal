//! What the output stream does to the emulator: output goes to the screen,
//! counting what scrolls away, and shell marks to the block trackers.

use std::time::{Duration, Instant};

use alacritty_terminal::grid::Dimensions;
use beerminal_core::block::{BlockTracker, StreamLine};
use beerminal_core::shell::{parse_mark, ShellContext, ShellEvent, ShellMark, ShellScope};

use super::{BlockSpacing, Emulator};
use crate::pieces::next_piece;
use crate::scroll::{ScrollProbe, Scrolled};

/// The bytes that move the cursor down `rows` rows.
fn empty_rows(rows: u16) -> Vec<u8> {
    vec![b'\n'; usize::from(rows)]
}

impl Emulator {
    /// Feeds output to the emulator in pieces, counting what scrolls away.
    pub(super) fn advance(&mut self, mut output: &[u8]) {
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

    pub(super) fn handle_mark(&mut self, payload: &[u8]) {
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
