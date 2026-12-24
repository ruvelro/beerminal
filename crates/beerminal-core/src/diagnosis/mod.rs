//! Diagnosis of failed commands with the help of a language model.
//!
//! Everything here is pure: what to send, how to judge what comes back and
//! how to turn a proposed file change into a safe, checked plan. Talking to
//! a model and writing files are ports.

mod context;
mod danger;
mod expected;
mod git;
mod partial;
mod patch;
mod proposal;
mod sensitive;

pub use context::{ErrorContext, SYSTEM_PROMPT};
pub use danger::destructive_reason;
pub use expected::fails_by_design;
pub use git::git_branch;
pub use partial::explanation_so_far;
pub use patch::{plan_patch, PatchError, PatchPlan};
pub use proposal::{Diagnosis, FilePatch, ProposedAction};
pub use sensitive::sensitive_file_reason;
