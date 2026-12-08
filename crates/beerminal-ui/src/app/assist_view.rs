//! The assistant's answer as panel lines, and the keys its panel takes.

use std::cell::Cell;

use beerminal_core::diagnosis::ProposedAction;
use beerminal_core::keys::{Key, KeyPress, NamedKey};
use beerminal_core::screen::{wrap_text, PanelLine, PanelTone};

use super::assist::{Shown, MAX_SHOWN_LINES};
use super::messages as text;

/// What a key means to the assistant's panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PanelKey {
    /// Enter: go on with whatever does not write to disk.
    Accept,
    /// ⌘Enter: go on, also when that changes a file.
    Apply,
    /// Escape.
    Dismiss,
    /// Move the text this many lines down (negative: up).
    Scroll(isize),
    /// A key the panel swallows so that it does not reach the shell.
    Other,
}

/// What `press` means to the panel; `None` for the window's own shortcuts
/// (⌘T, ⌘W, ⌘,…), which keep working while the panel is open.
pub(super) fn panel_key(press: &KeyPress) -> Option<PanelKey> {
    const PAGE: isize = MAX_SHOWN_LINES as isize;
    let enter = press.key == Key::Named(NamedKey::Enter);
    if press.modifiers.command {
        return enter.then_some(PanelKey::Apply);
    }
    Some(match press.key {
        Key::Named(NamedKey::Enter) => PanelKey::Accept,
        Key::Named(NamedKey::Escape) => PanelKey::Dismiss,
        Key::Named(NamedKey::Up) => PanelKey::Scroll(-1),
        Key::Named(NamedKey::Down) => PanelKey::Scroll(1),
        Key::Named(NamedKey::PageUp) => PanelKey::Scroll(-PAGE),
        Key::Named(NamedKey::PageDown) => PanelKey::Scroll(PAGE),
        _ => PanelKey::Other,
    })
}

pub(super) fn shown_lines(
    shown: &Shown,
    label: &str,
    width: usize,
    scroll: &Cell<usize>,
) -> Vec<PanelLine> {
    let muted = |line: String| PanelLine::new(line, PanelTone::Muted);
    let mut lines = vec![muted(text::answer_from(label))];
    lines.extend(
        wrap_text(&shown.diagnosis.explanation, width)
            .into_iter()
            .map(|line| PanelLine::new(line, PanelTone::Normal)),
    );
    let inner = width.saturating_sub(2);
    match (&shown.diagnosis.action, &shown.plan) {
        (Some(ProposedAction::Command(command)), _) => {
            lines.extend(window(
                prefixed(wrap_text(command, inner), PanelTone::Added, "$ "),
                scroll,
            ));
            if let Some(reason) = shown.warning {
                lines.push(PanelLine::new(text::dangerous_command(reason), PanelTone::Warning));
            }
            lines.push(muted(text::ACCEPT_COMMAND.to_owned()));
        }
        (Some(ProposedAction::Patch(patch)), Some(Ok(plan))) => {
            lines.push(muted(patch.path.clone()));
            let mut change = prefixed(wrap_text(&plan.removed, inner), PanelTone::Removed, "- ");
            change.extend(prefixed(wrap_text(&plan.added, inner), PanelTone::Added, "+ "));
            lines.extend(window(change, scroll));
            lines.push(muted(text::ACCEPT_PATCH.to_owned()));
        }
        (Some(ProposedAction::Patch(patch)), Some(Err(reason))) => {
            lines.push(muted(patch.path.clone()));
            lines.push(PanelLine::new(reason.clone(), PanelTone::Warning));
            lines.push(muted(text::CLOSE_ANSWER.to_owned()));
        }
        _ => lines.push(muted(text::CLOSE_ANSWER.to_owned())),
    }
    lines
}

fn prefixed(lines: Vec<String>, tone: PanelTone, prefix: &str) -> Vec<PanelLine> {
    lines.into_iter().map(|line| PanelLine::new(format!("{prefix}{line}"), tone)).collect()
}

/// The [`MAX_SHOWN_LINES`] of `body` that start `scroll` lines down, with a
/// note of where they are when there are more. Nothing is ever left out for
/// good: what is sent or applied can always be read whole by scrolling.
///
/// `scroll` is brought back within the text, so that scrolling the other
/// way responds at once.
pub(super) fn window(body: Vec<PanelLine>, scroll: &Cell<usize>) -> Vec<PanelLine> {
    let total = body.len();
    let first = scroll.get().min(total.saturating_sub(MAX_SHOWN_LINES));
    scroll.set(first);
    if total <= MAX_SHOWN_LINES {
        return body;
    }
    let mut shown: Vec<PanelLine> = body.into_iter().skip(first).take(MAX_SHOWN_LINES).collect();
    let last = first + shown.len();
    shown.push(PanelLine::new(text::lines_shown(first + 1, last, total), PanelTone::Muted));
    shown
}
