//! The status bar at the bottom of the window: the assistant, shortcuts
//! that can be clicked, where the shell is and how the last command went.

use std::time::{Duration, Instant};

use beerminal_core::block::Block;
use beerminal_core::diagnosis::git_branch;
use beerminal_core::keys::AppCommand;
use beerminal_core::ports::FileSystem;
use beerminal_core::screen::{Rgb, StatusBar, StatusSegment, StatusSide};
use beerminal_core::shell::{ShellContext, ShellScope};
use beerminal_core::theme::Palette;

use super::assist::AssistPhase;
use super::running::Running;
use super::status_text as text;
use crate::error::UiError;

/// What a click on a piece of the status bar does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusHit {
    /// The assistant: set it up, or explain the last failure.
    Ai,
    Command(AppCommand),
    /// The result of the last command: explain it if it failed.
    LastCommand,
}

/// What the status bar tells about one tab.
#[derive(Debug, Default)]
pub(crate) struct TabStatus {
    running: bool,
    /// Exit code and duration of the last command that finished.
    last: Option<(i32, Duration)>,
    branch: Option<String>,
    place: Option<String>,
}

impl TabStatus {
    pub(super) fn command_started(&mut self) {
        self.running = true;
    }

    pub(super) fn command_finished(&mut self, block: &Block) {
        self.running = false;
        if let Some(code) = block.exit_code {
            self.last = Some((code, block.duration.unwrap_or_default()));
        }
    }

    /// The shell is waiting for a command: note where it is. The branch is
    /// read only for a local shell, from the files of this machine.
    pub(super) fn prompt_ready(&mut self, context: &ShellContext, files: &dyn FileSystem) {
        self.running = false;
        let remote = context.scope != ShellScope::Local;
        let server =
            if remote { context.destination.as_deref().or(context.host.as_deref()) } else { None };
        self.place =
            context.cwd.as_deref().map(|cwd| text::place(cwd, context.home.as_deref(), server));
        self.branch = match (&context.cwd, remote) {
            (Some(cwd), false) => git_branch(cwd, files),
            _ => None,
        };
    }
}

/// The colors the bar uses, taken from the theme.
struct Colors {
    text: Rgb,
    muted: Rgb,
    accent: Rgb,
    good: Rgb,
    bad: Rgb,
    branch: Rgb,
}

impl Colors {
    fn of(palette: &Palette) -> Self {
        let style = palette.tab_bar_style();
        Self {
            text: palette.foreground,
            muted: style.muted,
            accent: style.accent,
            good: palette.ansi[2],
            bad: palette.ansi[1],
            branch: palette.ansi[5],
        }
    }
}

/// The pieces of the bar for a tab whose assistant is in `phase`, asking
/// the provider called `label`.
fn segments(
    phase: AssistPhase,
    label: &str,
    status: &TabStatus,
    palette: &Palette,
    now: Instant,
) -> Vec<StatusSegment<StatusHit>> {
    let colors = Colors::of(palette);
    let piece = |text: String, fg: Rgb, side, drop_order, hit| StatusSegment {
        text,
        fg,
        bg: None,
        bold: false,
        side,
        drop_order,
        hit,
    };

    let (ai_text, ai_color, ai_hit) = match phase {
        AssistPhase::Off => (text::AI_OFF.to_owned(), colors.muted, Some(StatusHit::Ai)),
        AssistPhase::Idle => (text::ai_idle(label), colors.text, Some(StatusHit::Ai)),
        AssistPhase::Offered => (text::ai_offered(label), colors.accent, Some(StatusHit::Ai)),
        AssistPhase::Confirming => (text::ai_confirming(label), colors.accent, None),
        AssistPhase::Waiting(asked) => {
            (text::ai_waiting(label, now.saturating_duration_since(asked)), colors.accent, None)
        }
        AssistPhase::Showing => (text::ai_answered(label), colors.good, None),
    };
    let mut ai = piece(ai_text, ai_color, StatusSide::Left, 0, ai_hit);
    ai.bold = matches!(phase, AssistPhase::Offered | AssistPhase::Waiting(_));
    let mut all = vec![ai];

    if let Some(place) = &status.place {
        all.push(piece(place.clone(), colors.muted, StatusSide::Left, 2, None));
    }
    if let Some(branch) = &status.branch {
        all.push(piece(text::branch(branch), colors.branch, StatusSide::Left, 3, None));
    }
    for (command, label) in text::SHORTCUTS {
        let hit = Some(StatusHit::Command(command));
        all.push(piece(label.to_owned(), colors.muted, StatusSide::Center, 4, hit));
    }
    let result = match (status.running, status.last) {
        (true, _) => {
            Some(piece(text::RUNNING.to_owned(), colors.accent, StatusSide::Right, 1, None))
        }
        (false, Some((0, took))) => {
            Some(piece(text::last_result(0, took), colors.good, StatusSide::Right, 1, None))
        }
        (false, Some((code, took))) => Some(piece(
            text::last_result(code, took),
            colors.bad,
            StatusSide::Right,
            1,
            Some(StatusHit::LastCommand),
        )),
        (false, None) => None,
    };
    all.extend(result);
    all
}

impl Running {
    /// Whether the window shows the status bar.
    pub(super) fn footer_visible(&self) -> bool {
        self.settings.config.status_bar
    }

    /// Draws the status bar for the shown tab, or forgets it when hidden.
    pub(super) fn draw_status_bar(&mut self, palette: &Palette, cols: u16) {
        if !self.footer_visible() {
            self.status_bar = None;
            return;
        }
        let now = Instant::now();
        let phase = self.tab.assistant.phase();
        let label = self.tab.assistant.provider_label().unwrap_or_default();
        let pieces = segments(phase, &label, &self.tab.status, palette, now);
        let bar = palette.tab_bar_style().bar;
        self.status_bar = Some(StatusBar::draw(&pieces, cols, bar));
        self.status_second = waited_seconds(phase, now);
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
            StatusHit::Command(command) => self.run_command(command).map(|_| ()),
        }
    }

    /// Whether a click at `column` of the status bar would do something.
    pub(super) fn status_bar_clickable(&self, column: u16) -> bool {
        self.status_bar.as_ref().is_some_and(|bar| bar.hit(column).is_some())
    }

    /// While the assistant is thinking, redraws once a second so the bar
    /// counts the wait. Returns when to wake up next; `None` otherwise, so
    /// that an idle window keeps no timer.
    pub(crate) fn status_tick(&mut self, now: Instant) -> Option<Instant> {
        if !self.footer_visible() {
            return None;
        }
        let AssistPhase::Waiting(asked) = self.tab.assistant.phase() else { return None };
        let waited = now.saturating_duration_since(asked).as_secs();
        if self.status_second != Some(waited) {
            self.request_redraw();
        }
        Some(asked + Duration::from_secs(waited + 1))
    }
}

/// The whole seconds the bar shows as waited, if it shows any.
fn waited_seconds(phase: AssistPhase, now: Instant) -> Option<u64> {
    match phase {
        AssistPhase::Waiting(asked) => Some(now.saturating_duration_since(asked).as_secs()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(phase: AssistPhase, status: &TabStatus) -> Vec<String> {
        segments(phase, "ChatGPT", status, &Palette::default_dark(), Instant::now())
            .into_iter()
            .map(|segment| segment.text)
            .collect()
    }

    #[test]
    fn a_fresh_tab_shows_the_assistant_and_the_shortcuts() {
        let shown = texts(AssistPhase::Idle, &TabStatus::default());
        assert_eq!(shown[0], "✦ ChatGPT");
        assert_eq!(shown.len(), 1 + text::SHORTCUTS.len());
        assert_eq!(texts(AssistPhase::Off, &TabStatus::default())[0], text::AI_OFF);
    }

    #[test]
    fn a_failed_command_can_be_clicked_to_be_explained() {
        let status = TabStatus { last: Some((2, Duration::from_secs(1))), ..TabStatus::default() };
        let pieces =
            segments(AssistPhase::Offered, "x", &status, &Palette::default_dark(), Instant::now());
        let last = pieces.last().unwrap();
        assert_eq!(last.text, "✗ 2 · 1,0 s");
        assert_eq!(last.hit, Some(StatusHit::LastCommand));
        assert_eq!(pieces[0].hit, Some(StatusHit::Ai));
        assert!(pieces[0].bold);
    }

    #[test]
    fn a_running_command_hides_the_last_result() {
        let mut status = TabStatus { last: Some((0, Duration::ZERO)), ..TabStatus::default() };
        status.command_started();
        assert_eq!(texts(AssistPhase::Idle, &status).last().unwrap(), text::RUNNING);
    }

    #[test]
    fn the_wait_is_counted_in_seconds() {
        let asked = Instant::now();
        let now = asked + Duration::from_millis(2_500);
        let pieces = segments(
            AssistPhase::Waiting(asked),
            "x",
            &TabStatus::default(),
            &Palette::default_dark(),
            now,
        );
        assert_eq!(pieces[0].text, "✦ x · pensando 2 s");
        assert_eq!(pieces[0].hit, None, "nothing to do while it thinks");
        assert_eq!(waited_seconds(AssistPhase::Waiting(asked), now), Some(2));
    }
}
