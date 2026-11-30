//! Builds blocks from the marks a shell emits.

use std::collections::VecDeque;
use std::time::Duration;

use super::block::{Block, BlockExtent};
use super::line::StreamLine;
use crate::shell::{ShellContext, ShellEvent, ShellMark};

const MAX_BLOCKS: usize = 500;

/// Keeps the recent blocks of a session.
#[derive(Debug, Default)]
pub struct BlockTracker {
    blocks: VecDeque<Block>,
    context: ShellContext,
    /// Where the prompt of the next command started.
    prompt_line: Option<StreamLine>,
    /// The current prompt was already reported as ready.
    prompt_announced: bool,
    next_id: u64,
}

impl BlockTracker {
    /// A tracker whose blocks are numbered from `first_id`, so that several
    /// trackers (one per shell) never produce the same block id.
    #[must_use]
    pub fn numbered_from(first_id: u64) -> Self {
        Self { next_id: first_id, ..Self::default() }
    }

    /// Whether a command is running right now.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.blocks.back().is_some_and(|block| block.exit_code.is_none())
    }

    /// Applies a mark seen when the cursor was on `line`, `at` after session
    /// start. Returns what the interface should be told, if anything.
    pub fn handle(&mut self, mark: ShellMark, line: StreamLine, at: Duration) -> Vec<ShellEvent> {
        let mut events = Vec::new();
        match mark {
            ShellMark::Context(context) => self.context = context,
            ShellMark::PromptStart => {
                // A prompt means nothing is running, whatever marks were missed.
                events.extend(self.finish_running(line, at, None));
                self.prompt_line = Some(line);
                self.prompt_announced = false;
            }
            // Shells redraw their prompt (after clearing the screen, or after
            // running a key binding); only the first drawing starts a new line.
            ShellMark::PromptEnd if self.prompt_announced => {}
            ShellMark::PromptEnd => {
                self.prompt_announced = true;
                events.push(ShellEvent::PromptReady(self.context.clone()));
            }
            ShellMark::Reply { id, data } => events.push(ShellEvent::QueryAnswered { id, data }),
            ShellMark::CommandStart { command } => {
                events.extend(self.finish_running(line, at, None));
                events.push(ShellEvent::CommandStarted(self.start(command, line, at)));
            }
            ShellMark::CommandEnd { exit_code } => {
                events.extend(self.finish_running(line, at, Some(exit_code)));
            }
            ShellMark::RemoteRequest { destination } => {
                events.push(ShellEvent::RemoteRequested { destination });
            }
            ShellMark::Names { commands, variables } => {
                events.push(ShellEvent::NamesChanged { commands, variables });
            }
        }
        events
    }

    /// The shell context most recently reported.
    #[must_use]
    pub fn context(&self) -> &ShellContext {
        &self.context
    }

    /// Blocks from oldest to newest.
    pub fn blocks(&self) -> impl DoubleEndedIterator<Item = &Block> {
        self.blocks.iter()
    }

    #[must_use]
    pub fn last(&self) -> Option<&Block> {
        self.blocks.back()
    }

    /// Forgets where blocks are; their commands and results are kept.
    pub fn invalidate_positions(&mut self) {
        for block in &mut self.blocks {
            block.extent = None;
        }
        self.prompt_line = None;
    }

    fn start(&mut self, command: String, line: StreamLine, at: Duration) -> Block {
        let first = self.prompt_line.take().filter(|prompt| *prompt <= line).unwrap_or(line);
        let block = Block {
            id: self.next_id,
            command,
            context: self.context.clone(),
            extent: Some(BlockExtent { first, output_start: line, end: None }),
            exit_code: None,
            started_at: at,
            duration: None,
        };
        self.next_id += 1;
        self.blocks.push_back(block.clone());
        if self.blocks.len() > MAX_BLOCKS {
            self.blocks.pop_front();
        }
        block
    }

    /// Closes the running block, if any. An unknown exit code is recorded as
    /// `-1` so the block no longer counts as running.
    fn finish_running(
        &mut self,
        line: StreamLine,
        at: Duration,
        exit_code: Option<i32>,
    ) -> Option<ShellEvent> {
        let block = self.blocks.back_mut().filter(|block| block.exit_code.is_none())?;
        block.exit_code = Some(exit_code.unwrap_or(-1));
        block.duration = Some(at.saturating_sub(block.started_at));
        if let Some(extent) = &mut block.extent {
            extent.end = Some(line.max(extent.output_start));
        }
        Some(ShellEvent::CommandFinished(block.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::BlockStatus;

    const fn secs(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    fn command(text: &str) -> ShellMark {
        ShellMark::CommandStart { command: text.to_owned() }
    }

    fn run(tracker: &mut BlockTracker, text: &str, prompt: i64, exit_code: i32, lines: i64) {
        tracker.handle(ShellMark::PromptStart, StreamLine(prompt), secs(0));
        tracker.handle(command(text), StreamLine(prompt + 1), secs(1));
        let end = StreamLine(prompt + 1 + lines);
        tracker.handle(ShellMark::CommandEnd { exit_code }, end, secs(3));
    }

    #[test]
    fn a_full_cycle_produces_a_finished_block() {
        let mut tracker = BlockTracker::default();
        run(&mut tracker, "ls", 10, 0, 4);
        let block = tracker.last().unwrap();
        assert_eq!(block.command, "ls");
        assert_eq!(block.status(), BlockStatus::Succeeded);
        assert_eq!(block.duration, Some(secs(2)));
        let extent = block.extent.unwrap();
        assert_eq!(extent.first, StreamLine(10));
        assert_eq!(extent.output_start, StreamLine(11));
        assert_eq!(extent.end, Some(StreamLine(15)));
    }

    #[test]
    fn failures_and_running_commands_are_distinguished() {
        let mut tracker = BlockTracker::default();
        run(&mut tracker, "false", 0, 1, 0);
        assert_eq!(tracker.last().unwrap().status(), BlockStatus::Failed);
        tracker.handle(command("sleep 9"), StreamLine(5), secs(4));
        assert_eq!(tracker.last().unwrap().status(), BlockStatus::Running);
        assert_eq!(tracker.blocks().count(), 2);
    }

    #[test]
    fn context_is_captured_when_the_command_starts() {
        let mut tracker = BlockTracker::default();
        let context = ShellContext { cwd: Some("/tmp".to_owned()), ..ShellContext::default() };
        tracker.handle(ShellMark::Context(context.clone()), StreamLine(0), secs(0));
        tracker.handle(command("pwd"), StreamLine(1), secs(0));
        tracker.handle(ShellMark::Context(ShellContext::default()), StreamLine(2), secs(0));
        assert_eq!(tracker.last().unwrap().context, context);
    }

    #[test]
    fn missing_marks_do_not_leave_blocks_running() {
        let mut tracker = BlockTracker::default();
        tracker.handle(command("first"), StreamLine(1), secs(0));
        tracker.handle(command("second"), StreamLine(4), secs(1));
        let statuses: Vec<_> = tracker.blocks().map(Block::status).collect();
        assert_eq!(statuses, [BlockStatus::Failed, BlockStatus::Running]);
        tracker.handle(ShellMark::PromptStart, StreamLine(6), secs(2));
        assert!(tracker.blocks().all(|block| block.exit_code.is_some()));
    }

    #[test]
    fn events_describe_the_command_cycle() {
        let mut tracker = BlockTracker::default();
        let line = StreamLine(0);
        assert!(tracker.handle(ShellMark::PromptStart, line, secs(0)).is_empty());
        let ready = tracker.handle(ShellMark::PromptEnd, line, secs(0));
        assert!(matches!(ready[..], [ShellEvent::PromptReady(_)]));
        let started = tracker.handle(command("ls"), line, secs(1));
        assert!(
            matches!(&started[..], [ShellEvent::CommandStarted(block)] if block.command == "ls")
        );
        let finished = tracker.handle(ShellMark::CommandEnd { exit_code: 2 }, line, secs(2));
        assert!(
            matches!(&finished[..], [ShellEvent::CommandFinished(block)] if block.exit_code == Some(2))
        );
        let mark = ShellMark::Names { commands: vec!["ls".to_owned()], variables: Vec::new() };
        let names = tracker.handle(mark, line, secs(2));
        assert!(
            matches!(&names[..], [ShellEvent::NamesChanged { commands, .. }] if commands == &["ls"])
        );
    }

    #[test]
    fn a_redrawn_prompt_is_reported_once() {
        let mut tracker = BlockTracker::default();
        let line = StreamLine(0);
        tracker.handle(ShellMark::PromptStart, line, secs(0));
        assert_eq!(tracker.handle(ShellMark::PromptEnd, line, secs(0)).len(), 1);
        assert!(tracker.handle(ShellMark::PromptEnd, line, secs(0)).is_empty());
        tracker.handle(ShellMark::PromptStart, line, secs(1));
        assert_eq!(tracker.handle(ShellMark::PromptEnd, line, secs(1)).len(), 1);
    }

    #[test]
    fn stray_end_marks_are_ignored() {
        let mut tracker = BlockTracker::default();
        tracker.handle(ShellMark::CommandEnd { exit_code: 0 }, StreamLine(1), secs(0));
        assert!(tracker.last().is_none());
    }

    #[test]
    fn old_blocks_are_dropped_and_positions_can_be_invalidated() {
        let mut tracker = BlockTracker::default();
        for index in 0..(MAX_BLOCKS as i64 + 5) {
            run(&mut tracker, "x", index * 3, 0, 1);
        }
        assert_eq!(tracker.blocks().count(), MAX_BLOCKS);
        assert_eq!(tracker.blocks().next().unwrap().id, 5);
        tracker.invalidate_positions();
        assert!(tracker.blocks().all(|block| block.extent.is_none()));
        assert_eq!(tracker.last().unwrap().command, "x");
    }
}
