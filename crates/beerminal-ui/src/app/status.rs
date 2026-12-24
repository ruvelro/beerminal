//! The status bar at the bottom of the window: the assistant, shortcuts
//! that can be clicked, where the shell is and how the last command went.

use std::time::{Duration, Instant};

use beerminal_core::block::Block;
use beerminal_core::config::ConfigValue;
use beerminal_core::diagnosis::git_branch;
use beerminal_core::keys::AppCommand;
use beerminal_core::ports::FileSystem;
use beerminal_core::screen::StatusBar;
use beerminal_core::shell::{ShellContext, ShellScope};
use beerminal_core::theme::Palette;

use super::assist_view::AssistPhase;
use super::notice::Notice;
use super::running::Running;
use super::settings_text::save_failed;
use super::status_text as text;
use crate::error::UiError;

const AUTOMATIC_KEY: &str = "ai.automatic";

/// What a click on a piece of the status bar does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusHit {
    /// The assistant: set it up, or explain the last failure.
    Ai,
    /// Turns on or off explaining every failure without being asked.
    Automatic,
    Command(AppCommand),
    /// The result of the last command: explain it if it failed.
    LastCommand,
}

/// What the status bar tells about one tab.
#[derive(Debug, Default)]
pub(crate) struct TabStatus {
    /// When the command still running started.
    running_since: Option<Instant>,
    /// Exit code and duration of the last command that finished.
    last: Option<(i32, Duration)>,
    branch: Option<String>,
    place: Option<String>,
    /// The server, for a remote shell.
    server: Option<String>,
}

impl TabStatus {
    pub(super) fn command_started(&mut self, now: Instant) {
        self.running_since = Some(now);
    }

    pub(super) fn command_finished(&mut self, block: &Block) {
        self.running_since = None;
        if let Some(code) = block.exit_code {
            self.last = Some((code, block.duration.unwrap_or_default()));
        }
    }

    /// The shell is waiting for a command: note where it is. The branch is
    /// read only for a local shell, from the files of this machine.
    pub(super) fn prompt_ready(&mut self, context: &ShellContext, files: &dyn FileSystem) {
        self.running_since = None;
        let remote = context.scope != ShellScope::Local;
        self.server =
            remote.then(|| context.destination.clone().or_else(|| context.host.clone())).flatten();
        self.place = context.cwd.as_deref().map(|cwd| text::place(cwd, context.home.as_deref()));
        self.branch = match (&context.cwd, remote) {
            (Some(cwd), false) => git_branch(cwd, files),
            _ => None,
        };
    }
}

impl Running {
    /// Whether the window shows the status bar.
    pub(super) fn footer_visible(&self) -> bool {
        self.settings.config.status_bar
    }

    fn bar_state(&self, now: Instant) -> BarState<'_> {
        BarState {
            phase: self.tab.assistant.phase(),
            label: self.tab.assistant.provider_label().unwrap_or_default(),
            automatic: self.settings.config.ai_automatic,
            status: &self.tab.status,
            shortcuts: &self.settings.config.shortcuts,
            now,
        }
    }

    /// Draws the status bar for the shown tab, or forgets it when hidden.
    pub(super) fn draw_status_bar(&mut self, palette: &Palette, cols: u16) {
        if !self.footer_visible() {
            self.status_bar = None;
            return;
        }
        let state = self.bar_state(Instant::now());
        let drawn = StatusBar::draw(&segments(&state, palette), cols, palette.tab_bar_style().bar);
        let counted = state.counted_seconds();
        self.status_bar = Some(drawn);
        self.status_second = counted;
    }

    /// A click on the status bar at `column`.
    pub(super) fn click_status_bar(&mut self, column: u16) -> Result<(), UiError> {
        let Some(hit) = self.status_bar.as_ref().and_then(|bar| bar.hit(column)) else {
            return Ok(());
        };
        match hit {
            StatusHit::Ai if self.tab.assistant.phase() == AssistPhase::Off => {
                if self.settings_panel.is_none() {
                    self.toggle_settings();
                }
                Ok(())
            }
            StatusHit::Ai | StatusHit::LastCommand => self.diagnose(),
            StatusHit::Automatic => self.toggle_automatic(),
            StatusHit::Command(command) => self.run_command(command).map(|_| ()),
        }
    }

    /// Saves the opposite of `ai.automatic` to the configuration file.
    fn toggle_automatic(&mut self) -> Result<(), UiError> {
        let value = ConfigValue::Flag(!self.settings.config.ai_automatic);
        match self.settings_source.save(AUTOMATIC_KEY, Some(&value)) {
            Ok(()) => self.reload_settings(),
            Err(reason) => {
                self.tab.notice = Some(Notice::info(save_failed(&reason)));
                self.request_redraw();
                Ok(())
            }
        }
    }

    /// Whether a click at `column` of the status bar would do something.
    pub(super) fn status_bar_clickable(&self, column: u16) -> bool {
        self.status_bar.as_ref().is_some_and(|bar| bar.hit(column).is_some())
    }

    /// While the bar counts seconds (the assistant thinking or a command
    /// running), redraws when the count changes. Returns when to wake up
    /// next; `None` otherwise, so that an idle window keeps no timer.
    pub(crate) fn status_tick(&mut self, now: Instant) -> Option<Instant> {
        // A count nobody can see is not kept up: it is drawn when the window shows.
        if !self.footer_visible() || self.occluded {
            return None;
        }
        let state = self.bar_state(now);
        let since = state.counting_since()?;
        let counted = state.counted_seconds()?;
        if self.status_second != Some(counted) {
            self.request_redraw();
        }
        Some(since + Duration::from_secs(next_change(counted)))
    }
}

/// The second at which a count that shows `counted` seconds reads
/// differently: past the hour only minutes are shown, so nothing wakes up
/// in between.
fn next_change(counted: u64) -> u64 {
    const HOUR: u64 = 3600;
    if counted < HOUR {
        counted + 1
    } else {
        (counted / 60 + 1) * 60
    }
}

#[path = "status_pieces.rs"]
mod pieces;
use pieces::{segments, BarState};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_count_wakes_up_once_a_minute() {
        assert_eq!(next_change(0), 1);
        assert_eq!(next_change(3599), 3600);
        assert_eq!(next_change(3600), 3660);
        assert_eq!(next_change(3725), 3780);
    }
}
