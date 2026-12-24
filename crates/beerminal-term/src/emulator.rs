//! The emulated screen plus everything derived from the output stream.

use std::time::{Duration, Instant};

use alacritty_terminal::grid::Scroll;
use alacritty_terminal::term::{Config, Osc52, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use beerminal_core::block::{Block, BlockTracker};
use beerminal_core::ports::ScrollRequest;
use beerminal_core::screen::GridSize;
use beerminal_core::shell::{MarkScanner, Segment, SessionNonce};

use crate::dimensions::TermDimensions;
use crate::listener::SessionListener;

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

    fn in_alternate_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }
}

#[path = "emulator_marks.rs"]
mod marks;
#[path = "emulator_view.rs"]
mod view;

#[cfg(test)]
#[path = "emulator_tests.rs"]
mod tests;
