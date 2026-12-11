//! What the command that just ended suggests typing next.

use std::collections::HashSet;

use beerminal_core::correction::correct_line;
use beerminal_core::followup::follow_up;

/// A whole line offered dimmed at an empty prompt; moving right takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Offer {
    /// The command that failed, with its typo fixed.
    Correction(String),
    /// The step that usually follows the command that worked.
    FollowUp(String),
}

impl Offer {
    /// What to offer after `command` ended with `exit_code`, if anything.
    pub(crate) fn after(command: &str, exit_code: i32, known: &HashSet<String>) -> Option<Self> {
        correct_line(command, exit_code, known)
            .map(Self::Correction)
            .or_else(|| follow_up(command, exit_code).map(Self::FollowUp))
    }

    /// The line offered.
    pub(crate) fn line(&self) -> &str {
        match self {
            Self::Correction(line) | Self::FollowUp(line) => line,
        }
    }

    /// The line, when it fixes a mistake and so deserves to be said in words.
    pub(crate) fn correction(&self) -> Option<&str> {
        match self {
            Self::Correction(line) => Some(line),
            Self::FollowUp(_) => None,
        }
    }
}
