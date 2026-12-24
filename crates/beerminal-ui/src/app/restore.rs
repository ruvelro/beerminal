//! Reopening the tabs and panes of the last time, and remembering these.

use beerminal_core::ports::SavedTab;
use beerminal_core::screen::PaneTree;

use super::running::Running;
use super::tab::Tab;
use crate::error::UiError;

impl Running {
    /// Reopens the tabs that were open last time, after the first one.
    pub(super) fn restore_tabs(&mut self, tabs: Vec<SavedTab>) -> Result<(), UiError> {
        self.restoring = true;
        for tab in tabs {
            // A tab that cannot be reopened is left out: the rest still are.
            if self.open_tab(Some(tab.first_leaf().clone())).is_ok() {
                let _ = self.restore_panes(&tab);
            }
        }
        let shown = self.select_tab(0);
        self.restoring = false;
        self.save_state();
        shown
    }

    /// Splits the current terminal as `saved` was: it stands for the first
    /// pane of `saved`, already in its directory. Panes the window has no
    /// room for now are left out.
    pub(super) fn restore_panes(&mut self, saved: &SavedTab) -> Result<(), UiError> {
        let PaneTree::Split(split) = saved else {
            return Ok(());
        };
        if !self.can_split(split.direction) {
            return self.restore_panes(&split.first);
        }
        let here = self.tab.id;
        let directory = split.second.first_leaf().clone();
        self.split_in(split.direction, split.permille, Some(directory))?;
        self.restore_panes(&split.second)?;
        self.focus_pane(here)?;
        self.restore_panes(&split.first)
    }

    /// Remembers the open tabs for the next launch, if the user wants that.
    pub(crate) fn save_state(&self) {
        if !self.settings.config.restore_session || self.restoring {
            return;
        }
        let terminals: Vec<&Tab> = self.ordered_tabs().collect();
        let directory =
            |id| terminals.iter().find(|tab| tab.id == id).and_then(|tab| tab.cwd.clone());
        let tabs: Vec<SavedTab> = terminals
            .chunk_by(|one, next| one.group == next.group)
            .filter_map(|panes| match self.tree_of(panes[0].group) {
                Some(tree) => tree.filter_map(&mut |id| directory(*id)),
                None => panes[0].cwd.clone().map(PaneTree::Leaf),
            })
            .collect();
        self.window_state.save(&tabs);
    }
}
