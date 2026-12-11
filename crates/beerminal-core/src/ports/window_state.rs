//! Port for remembering which tabs were open, to reopen them next time.

use std::path::PathBuf;

use crate::screen::SplitDirection;

/// A tab as it is remembered: where each of its panes was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedTab {
    /// The directory of each pane, in the order they are laid out.
    pub directories: Vec<PathBuf>,
    /// How the panes shared the window; of no consequence with one.
    pub direction: SplitDirection,
}

impl SavedTab {
    /// A tab with a single terminal.
    #[must_use]
    pub fn single(directory: PathBuf) -> Self {
        Self { directories: vec![directory], direction: SplitDirection::default() }
    }
}

pub trait WindowStateStore {
    /// The tabs open when the window was last closed, left to right, each
    /// with a directory at least. Empty if nothing was saved or it cannot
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
