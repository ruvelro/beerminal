//! What the status bar says, piece by piece, for the state of a tab.

use std::time::Instant;

use beerminal_core::keys::Shortcuts;
use beerminal_core::screen::{Rgb, StatusSegment, StatusSide};
use beerminal_core::theme::Palette;

use super::super::assist_view::AssistPhase;
use super::super::status_text as text;
use super::{StatusHit, TabStatus};

/// Everything the bar shows for the tab in front.
pub(super) struct BarState<'a> {
    pub(super) phase: AssistPhase,
    /// The provider's name.
    pub(super) label: String,
    /// Whether failures are explained without being asked.
    pub(super) automatic: bool,
    pub(super) status: &'a TabStatus,
    pub(super) shortcuts: &'a Shortcuts,
    pub(super) now: Instant,
}

impl BarState<'_> {
    /// When the counter the bar shows started: the wait for the assistant,
    /// or else the command running.
    pub(super) fn counting_since(&self) -> Option<Instant> {
        match self.phase {
            AssistPhase::Waiting(asked) => Some(asked),
            _ => self.status.running_since,
        }
    }

    /// The whole seconds the bar's counter shows, if it shows one.
    pub(super) fn counted_seconds(&self) -> Option<u64> {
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
pub(super) fn segments(state: &BarState<'_>, palette: &Palette) -> Vec<StatusSegment<StatusHit>> {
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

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
