//! The assistant's answer as panel lines.

use beerminal_core::diagnosis::ProposedAction;
use beerminal_core::screen::{wrap_text, PanelLine, PanelTone};

use super::assist::{Shown, MAX_SHOWN_LINES};
use super::messages as text;

pub(super) fn shown_lines(shown: &Shown, label: &str, width: usize) -> Vec<PanelLine> {
    let muted = |line: String| PanelLine::new(line, PanelTone::Muted);
    let mut lines = vec![muted(text::answer_from(label))];
    lines.extend(
        wrap_text(&shown.diagnosis.explanation, width)
            .into_iter()
            .map(|line| PanelLine::new(line, PanelTone::Normal)),
    );
    match (&shown.diagnosis.action, &shown.plan) {
        (Some(ProposedAction::Command(command)), _) => {
            lines.extend(clipped(
                wrap_text(command, width.saturating_sub(2)),
                PanelTone::Added,
                "$ ",
            ));
            if let Some(reason) = shown.warning {
                lines.push(PanelLine::new(text::dangerous_command(reason), PanelTone::Warning));
            }
            lines.push(muted(text::ACCEPT_COMMAND.to_owned()));
        }
        (Some(ProposedAction::Patch(patch)), Some(Ok(plan))) => {
            lines.push(muted(patch.path.clone()));
            lines.extend(clipped(
                wrap_text(&plan.removed, width.saturating_sub(2)),
                PanelTone::Removed,
                "- ",
            ));
            lines.extend(clipped(
                wrap_text(&plan.added, width.saturating_sub(2)),
                PanelTone::Added,
                "+ ",
            ));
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

/// At most [`MAX_SHOWN_LINES`] of `lines`, each with `prefix`, noting any omission.
pub(super) fn clipped(lines: Vec<String>, tone: PanelTone, prefix: &str) -> Vec<PanelLine> {
    let omitted = lines.len().saturating_sub(MAX_SHOWN_LINES);
    let mut shown: Vec<PanelLine> = lines
        .into_iter()
        .take(MAX_SHOWN_LINES)
        .map(|line| PanelLine::new(format!("{prefix}{line}"), tone))
        .collect();
    if omitted > 0 {
        shown.push(PanelLine::new(text::lines_omitted(omitted), PanelTone::Muted));
    }
    shown
}
