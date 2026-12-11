//! Reopening the tabs and panes of the last time, and remembering these.

use beerminal_core::ports::SavedTab;

use super::running::Running;
use super::tab::Tab;
use crate::error::UiError;

impl Running {
    /// Reopens the tabs that were open last time, after the first one.
    pub(super) fn restore_tabs(&mut self, tabs: Vec<SavedTab>) -> Result<(), UiError> {
        for tab in tabs {
            let mut directories = tab.directories.into_iter();
            self.open_tab(directories.next())?;
            self.restore_panes(tab.direction, directories.collect())?;
        }
        self.select_tab(0)
    }

    /// Remembers the open tabs for the next launch, if the user wants that.
    pub(crate) fn save_state(&self) {
        if !self.settings.config.restore_session {
            return;
        }
        let terminals: Vec<&Tab> = self.ordered_tabs().collect();
        let tabs: Vec<SavedTab> = terminals
            .chunk_by(|one, next| one.group == next.group)
            .map(|panes| SavedTab {
                directories: panes.iter().filter_map(|pane| pane.cwd.clone()).collect(),
                direction: panes[0].direction,
            })
            .filter(|tab| !tab.directories.is_empty())
            .collect();
        self.window_state.save(&tabs);
    }
}
