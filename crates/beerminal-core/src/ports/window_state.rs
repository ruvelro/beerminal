//! Port for remembering which tabs were open, to reopen them next time.

use std::path::PathBuf;

use crate::screen::PaneTree;

/// A tab as it is remembered: the directory of each of its panes, split
/// as they were.
pub type SavedTab = PaneTree<PathBuf>;

pub trait WindowStateStore {
    /// The tabs open when the window was last closed, left to right. Empty if nothing was saved or it cannot
    /// be read.
    fn load(&self) -> Vec<SavedTab>;

    /// Remembers `tabs`. Failures are not reported: the next launch simply
    /// starts with a single tab.
    fn save(&self, tabs: &[SavedTab]);
}

/// For when there is nowhere to keep the state.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoWindowState;

impl WindowStateStore for NoWindowState {
    fn load(&self) -> Vec<SavedTab> {
        Vec::new()
    }

    fn save(&self, _tabs: &[SavedTab]) {}
}
