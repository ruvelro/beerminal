//! The status bar at the bottom of the window: the assistant, shortcuts
//! that can be clicked, where the shell is and how the last command went.

use std::time::{Duration, Instant};

use beerminal_core::block::Block;
use beerminal_core::config::ConfigValue;
use beerminal_core::diagnosis::git_branch;
use beerminal_core::keys::{AppCommand, Shortcuts};
use beerminal_core::ports::FileSystem;
use beerminal_core::screen::{Rgb, StatusBar, StatusSegment, StatusSide};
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

/// Everything the bar shows for the tab in front.
struct BarState<'a> {
    phase: AssistPhase,
    /// The provider's name.
    label: String,
    /// Whether failures are explained without being asked.
    automatic: bool,
    status: &'a TabStatus,
    shortcuts: &'a Shortcuts,
    now: Instant,
}

impl BarState<'_> {
    /// When the counter the bar shows started: the wait for the assistant,
    /// or else the command running.
    fn counting_since(&self) -> Option<Instant> {
        match self.phase {
            AssistPhase::Waiting(asked) => Some(asked),
            _ => self.status.running_since,
        }
    }

    /// The whole seconds the bar's counter shows, if it shows one.
    fn counted_seconds(&self) -> Option<u64> {
        self.counting_since().map(|since| self.now.saturating_duration_since(since).as_secs())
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
    remote: Rgb,
    background: Rgb,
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
            remote: palette.ansi[4],
            background: palette.background,
        }
    }
}

fn piece(
    text: String,
    fg: Rgb,
    side: StatusSide,
    drop_order: u8,
    hit: Option<StatusHit>,
) -> StatusSegment<StatusHit> {
    StatusSegment { text, fg, bg: None, bold: false, side, drop_order, hit }
}

/// The pieces of the bar, in order. When the window is narrow, the
/// shortcuts give way first, then the branch and the automatic switch,
/// then the directory.
fn segments(state: &BarState<'_>, palette: &Palette) -> Vec<StatusSegment<StatusHit>> {
    let colors = Colors::of(palette);
    let mut all = vec![assistant_piece(state, &colors)];
    if state.phase != AssistPhase::Off {
        let (label, color) = if state.automatic {
            (text::AUTOMATIC_ON, colors.accent)
        } else {
            (text::AUTOMATIC_OFF, colors.muted)
        };
        let hit = Some(StatusHit::Automatic);
        all.push(piece(label.to_owned(), color, StatusSide::Left, 3, hit));
    }
    let status = state.status;
    if let Some(server) = &status.server {
        let mut remote = piece(text::remote(server), colors.background, StatusSide::Left, 1, None);
        remote.bg = Some(colors.remote);
        remote.bold = true;
        all.push(remote);
    }
    if let Some(place) = &status.place {
        all.push(piece(place.clone(), colors.muted, StatusSide::Left, 2, None));
    }
    if let Some(branch) = &status.branch {
        all.push(piece(text::branch(branch), colors.branch, StatusSide::Left, 3, None));
    }
    for (command, name) in text::SHORTCUTS {
        let hit = Some(StatusHit::Command(command));
        let label = text::shortcut(state.shortcuts, command, name);
        all.push(piece(label, colors.muted, StatusSide::Center, 4, hit));
    }
    all.extend(result_piece(state, &colors));
    all
}

fn assistant_piece(state: &BarState<'_>, colors: &Colors) -> StatusSegment<StatusHit> {
    let label = state.label.as_str();
    let (shown, color, hit) = match state.phase {
        AssistPhase::Off => (text::AI_OFF.to_owned(), colors.muted, Some(StatusHit::Ai)),
        AssistPhase::Idle => (text::ai_idle(label), colors.text, Some(StatusHit::Ai)),
        AssistPhase::Offered => (text::ai_offered(label), colors.accent, Some(StatusHit::Ai)),
        AssistPhase::Confirming => (text::ai_confirming(label), colors.accent, None),
        AssistPhase::Waiting(asked) => {
            let waited = state.now.saturating_duration_since(asked);
            (text::ai_waiting(label, waited), colors.accent, None)
        }
        AssistPhase::Showing => (text::ai_answered(label), colors.good, None),
    };
    let mut ai = piece(shown, color, StatusSide::Left, 0, hit);
    ai.bold = matches!(state.phase, AssistPhase::Offered | AssistPhase::Waiting(_));
    ai
}

/// The command running, or how the last one went.
fn result_piece(state: &BarState<'_>, colors: &Colors) -> Option<StatusSegment<StatusHit>> {
    let right = |text: String, color: Rgb, hit| piece(text, color, StatusSide::Right, 1, hit);
    if let Some(since) = state.status.running_since {
        let took = state.now.saturating_duration_since(since);
        return Some(right(text::running(took), colors.accent, None));
    }
    match state.status.last? {
        (0, took) => Some(right(text::last_result(0, took), colors.good, None)),
        (code, took) => {
            Some(right(text::last_result(code, took), colors.bad, Some(StatusHit::LastCommand)))
        }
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

    fn state<'a>(phase: AssistPhase, status: &'a TabStatus, now: Instant) -> BarState<'a> {
        static SHORTCUTS: std::sync::OnceLock<Shortcuts> = std::sync::OnceLock::new();
        let shortcuts = SHORTCUTS.get_or_init(Shortcuts::default);
        BarState { phase, label: "ChatGPT".to_owned(), automatic: false, status, shortcuts, now }
    }

    fn pieces(state: &BarState<'_>) -> Vec<StatusSegment<StatusHit>> {
        segments(state, &Palette::default_dark())
    }

    fn texts(phase: AssistPhase, status: &TabStatus) -> Vec<String> {
        pieces(&state(phase, status, Instant::now())).into_iter().map(|piece| piece.text).collect()
    }

    #[test]
    fn a_fresh_tab_shows_the_assistant_its_switch_and_the_shortcuts() {
        let shown = texts(AssistPhase::Idle, &TabStatus::default());
        assert_eq!(shown[0], "✦ ChatGPT");
        assert_eq!(shown[1], text::AUTOMATIC_OFF);
        assert_eq!(shown.len(), 2 + text::SHORTCUTS.len());
        let off = texts(AssistPhase::Off, &TabStatus::default());
        assert_eq!(off[0], text::AI_OFF);
        assert_eq!(off.len(), 1 + text::SHORTCUTS.len(), "no switch without an assistant");
    }

    #[test]
    fn the_switch_says_whether_failures_are_explained_alone() {
        let status = TabStatus::default();
        let on = BarState { automatic: true, ..state(AssistPhase::Idle, &status, Instant::now()) };
        let switch = &pieces(&on)[1];
        assert_eq!(switch.text, text::AUTOMATIC_ON);
        assert_eq!(switch.hit, Some(StatusHit::Automatic));
    }

    #[test]
    fn a_failed_command_can_be_clicked_to_be_explained() {
        let status = TabStatus { last: Some((2, Duration::from_secs(1))), ..TabStatus::default() };
        let shown = pieces(&state(AssistPhase::Offered, &status, Instant::now()));
        let last = shown.last().unwrap();
        assert_eq!(last.text, "✗ 2 · 1,0 s");
        assert_eq!(last.hit, Some(StatusHit::LastCommand));
        assert_eq!(shown[0].hit, Some(StatusHit::Ai));
        assert!(shown[0].bold);
    }

    #[test]
    fn a_running_command_is_timed_instead_of_the_last_result() {
        let started = Instant::now();
        let mut status = TabStatus { last: Some((0, Duration::ZERO)), ..TabStatus::default() };
        status.command_started(started);
        let later = state(AssistPhase::Idle, &status, started + Duration::from_millis(3_200));
        assert_eq!(pieces(&later).last().unwrap().text, "● ejecutando 3 s");
        assert_eq!(later.counted_seconds(), Some(3));
    }

    #[test]
    fn the_wait_for_the_assistant_is_counted_first() {
        let asked = Instant::now();
        let status = TabStatus { running_since: Some(asked), ..TabStatus::default() };
        let now = asked + Duration::from_millis(2_500);
        let waiting = state(AssistPhase::Waiting(asked), &status, now);
        let first = &pieces(&waiting)[0];
        assert_eq!(first.text, "✦ ChatGPT · pensando 2 s");
        assert_eq!(first.hit, None, "nothing to do while it thinks");
        assert_eq!(waiting.counting_since(), Some(asked));
    }

    #[test]
    fn a_remote_shell_names_its_server() {
        let status = TabStatus { server: Some("web1".to_owned()), ..TabStatus::default() };
        let shown = pieces(&state(AssistPhase::Idle, &status, Instant::now()));
        let remote = shown.iter().find(|piece| piece.text == "SSH web1").unwrap();
        assert!(remote.bg.is_some(), "it stands out");
        assert_eq!(remote.drop_order, 1);
    }
}
