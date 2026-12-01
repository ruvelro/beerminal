//! Port for remembering which tabs were open, to reopen them next time.

use std::path::PathBuf;

pub trait WindowStateStore {
    /// The directories of the tabs open when the window was last closed,
    /// left to right. Empty if nothing was saved or it cannot be read.
    fn load(&self) -> Vec<PathBuf>;

    /// Remembers `tabs`. Failures are not reported: the next launch simply
    /// starts with a single tab.
    fn save(&self, tabs: &[PathBuf]);
}

/// For when there is nowhere to keep the state.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoWindowState;

impl WindowStateStore for NoWindowState {
    fn load(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    fn save(&self, _tabs: &[PathBuf]) {}
}
