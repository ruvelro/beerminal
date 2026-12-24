//! Opening, closing and switching tabs, and routing events to them.

use beerminal_core::ports::SessionEvent;
use beerminal_core::screen::{sanitize_title, GridSize, TabBarHit, TabLabel};
use beerminal_core::shell::ShellEvent;

use super::mouse::MouseState;
use super::running::Running;
use super::tab::{Tab, TabGroup, TabId, TabRequest};
use crate::error::UiError;

impl Running {
    /// Whether the row of tabs is shown: only when there is a choice.
    pub(super) fn bar_visible(&self) -> bool {
        self.settings.config.tab_bar_always || self.tab_count() > 1
    }

    /// How many tabs the bar has; one with several panes counts once.
    pub(super) fn tab_count(&self) -> usize {
        self.groups().len()
    }

    /// The tabs of the bar, left to right.
    pub(super) fn groups(&self) -> Vec<TabGroup> {
        let mut groups: Vec<TabGroup> = self.ordered_tabs().map(|tab| tab.group).collect();
        groups.dedup();
        groups
    }

    /// Every tab, in no particular order.
    pub(super) fn all_tabs(&mut self) -> impl Iterator<Item = &mut Tab> {
        std::iter::once(&mut self.tab).chain(self.others.iter_mut())
    }

    /// Every terminal, left to right: the panes of a tab are together.
    pub(super) fn ordered_tabs(&self) -> impl Iterator<Item = &Tab> {
        let (before, after) = self.others.split_at(self.position.min(self.others.len()));
        before.iter().chain(std::iter::once(&self.tab)).chain(after)
    }

    pub(super) fn tab_labels(&self) -> Vec<TabLabel> {
        // A tab with panes is named after the one that last had the keyboard.
        let mut shown: Vec<(&Tab, bool)> = Vec::new();
        for tab in self.ordered_tabs() {
            match shown.last_mut() {
                Some((named, attention)) if named.group == tab.group => {
                    *attention |= tab.attention;
                    if tab.focused_at > named.focused_at {
                        *named = tab;
                    }
                }
                _ => shown.push((tab, tab.attention)),
            }
        }
        let label = |(tab, attention): (&Tab, bool)| TabLabel {
            title: tab.label(),
            active: tab.group == self.tab.group,
            attention,
        };
        shown.into_iter().map(label).collect()
    }

    /// Opens a tab next to the current one, in the same directory, and shows it.
    pub(super) fn new_tab(&mut self) -> Result<(), UiError> {
        let working_directory = self.tab.cwd.clone();
        self.open_tab(working_directory)
    }

    pub(super) fn open_tab(
        &mut self,
        working_directory: Option<std::path::PathBuf>,
    ) -> Result<(), UiError> {
        let tab = self.spawn_tab(working_directory, self.terminal_grid())?;
        self.show_new(tab)
    }

    /// Starts a terminal of `grid` cells that is not yet anywhere.
    pub(super) fn spawn_tab(
        &mut self,
        working_directory: Option<std::path::PathBuf>,
        grid: GridSize,
    ) -> Result<Tab, UiError> {
        let palette = self.palette().clone();
        self.tab_factory.open(TabRequest {
            settings: &self.settings,
            palette: &palette,
            grid,
            cell: self.renderer.layout().cell,
            ai_provider: self.ai_provider.clone(),
            working_directory,
        })
    }

    /// Puts `tab` right after the current terminal and gives it the keyboard.
    pub(super) fn show_new(&mut self, tab: Tab) -> Result<(), UiError> {
        let previous = std::mem::replace(&mut self.tab, tab);
        self.others.insert(self.position.min(self.others.len()), previous);
        self.position += 1;
        self.tab_shown()
    }

    /// Shows the tab at `index` of the bar, counting from the left, with
    /// the keyboard in the pane that last had it. Unknown ones are ignored.
    pub(super) fn select_tab(&mut self, index: usize) -> Result<(), UiError> {
        let Some(group) = self.groups().get(index).copied() else {
            return Ok(());
        };
        if group == self.tab.group {
            return Ok(());
        }
        let last_used = self
            .ordered_tabs()
            .enumerate()
            .filter(|(_, tab)| tab.group == group)
            .max_by_key(|(_, tab)| tab.focused_at)
            .map(|(place, _)| place);
        last_used.map_or(Ok(()), |place| self.focus_at(place))
    }

    /// Gives the keyboard to the terminal at `index`, counting all of them
    /// from the left. Unknown ones are ignored.
    pub(super) fn focus_at(&mut self, index: usize) -> Result<(), UiError> {
        if index == self.position || index > self.others.len() {
            return Ok(());
        }
        let (source, slot) = switch_slots(self.position, index);
        let chosen = self.others.remove(source);
        let previous = std::mem::replace(&mut self.tab, chosen);
        self.others.insert(slot.min(self.others.len()), previous);
        self.position = index;
        self.tab_shown()
    }

    /// Moves `steps` tabs to the right (negative: left), wrapping around.
    pub(super) fn cycle_tab(&mut self, steps: isize) -> Result<(), UiError> {
        let groups = self.groups();
        let current = groups.iter().position(|group| *group == self.tab.group).unwrap_or(0);
        let target = (current as isize + steps).rem_euclid(groups.len() as isize);
        self.select_tab(target as usize)
    }

    /// Removes the tab `id` (its shell ended, or the user dismissed it).
    /// Returns `true` when it was the last one and the window must close.
    pub(super) fn close_tab(&mut self, id: TabId) -> Result<bool, UiError> {
        if self.tab.id == id {
            if self.others.is_empty() {
                return Ok(true);
            }
            let next = self.successor();
            let closed = std::mem::replace(&mut self.tab, self.others.remove(next));
            self.position = next;
            self.pane_closed(closed.group, closed.id);
        } else if let Some(index) = self.others.iter().position(|tab| tab.id == id) {
            let closed = self.others.remove(index);
            self.pane_closed(closed.group, closed.id);
            if index < self.position {
                self.position -= 1;
            }
        } else {
            return Ok(false);
        }
        self.tab_shown()?;
        Ok(false)
    }

    /// Closes the tab `id` because the user asked to. The window never
    /// closes this way: closing the only tab leaves a fresh one in its place.
    pub(super) fn dismiss_tab(&mut self, id: TabId) -> Result<(), UiError> {
        if self.tab.id == id && self.others.is_empty() {
            self.open_tab(None)?;
        }
        self.close_tab(id).map(drop)
    }

    pub(super) fn dismiss_active_tab(&mut self) -> Result<(), UiError> {
        self.dismiss_tab(self.tab.id)
    }

    /// A click on the tab bar at `column`; `middle` for the middle button,
    /// which closes the tab under it.
    pub(super) fn click_tab_bar(&mut self, column: u16, middle: bool) -> Result<(), UiError> {
        let hit = self.tab_bar.as_ref().and_then(|bar| bar.hit(column));
        match (hit, middle) {
            (Some(TabBarHit::Close(index)), _) | (Some(TabBarHit::Tab(index)), true) => {
                // With all its panes.
                let group = self.groups().get(index).copied();
                let panes: Vec<TabId> = self
                    .ordered_tabs()
                    .filter(|tab| Some(tab.group) == group)
                    .map(|tab| tab.id)
                    .collect();
                for id in panes {
                    self.dismiss_tab(id)?;
                }
            }
            (Some(TabBarHit::Tab(index)), false) => self.select_tab(index)?,
            (Some(TabBarHit::NewTab), false) => self.new_tab()?,
            (Some(TabBarHit::NewTab), true) | (None, _) => {}
        }
        Ok(())
    }

    /// The place among the others of the terminal that follows the current
    /// one when it closes.
    fn successor(&self) -> usize {
        let groups: Vec<TabGroup> = self.others.iter().map(|tab| tab.group).collect();
        successor_of(self.tab.group, self.position, &groups)
    }

    /// The visible tab or the set of tabs changed: adjust the window to it.
    pub(super) fn tab_shown(&mut self) -> Result<(), UiError> {
        self.focus_clock += 1;
        self.tab.focused_at = self.focus_clock;
        let group = self.tab.group;
        for pane in self.all_tabs().filter(|pane| pane.group == group) {
            pane.attention = false;
            pane.content_seen();
        }
        self.mouse = MouseState::default();
        self.renderer.invalidate();
        self.show_title();
        // The bar appearing or disappearing changes the room for the terminal.
        self.fit_grid()
    }

    pub(super) fn show_title(&self) {
        self.set_title(&self.tab.label());
    }

    /// Handles what a session reported. Returns `true` when its tab was the
    /// last one and the window must close.
    pub(crate) fn session_event(
        &mut self,
        id: TabId,
        event: SessionEvent,
    ) -> Result<bool, UiError> {
        let active = self.tab.id == id;
        match event {
            SessionEvent::Exited => return self.close_tab(id),
            // Tabs that are not visible are drawn when they are shown; until
            // then they have nothing more to announce.
            SessionEvent::ContentChanged => {
                let group = self.tab.group;
                let occluded = self.occluded;
                let visible = self.all_tabs().find(|tab| tab.id == id && tab.group == group);
                // A covered window draws nothing: the change stays announced,
                // so the reader says no more until the window shows again.
                if let Some(tab) = visible.filter(|_| !occluded) {
                    tab.content_seen();
                    self.request_redraw();
                }
            }
            SessionEvent::TitleChanged(title) => {
                if let Some(tab) = self.all_tabs().find(|tab| tab.id == id) {
                    tab.title = sanitize_title(&title);
                }
                self.titles_changed();
            }
            SessionEvent::Bell => {
                self.ring_bell();
                self.call_attention(id);
            }
            SessionEvent::Shell(event) => {
                if let ShellEvent::CommandFinished(block) = event.as_ref() {
                    // Worth a notification only if the user is not watching it end.
                    if !active || !self.focused {
                        self.notify_finished(block);
                    }
                }
                if matches!(
                    *event,
                    ShellEvent::CommandFinished(_) | ShellEvent::RemoteRequested { .. }
                ) {
                    self.call_attention(id);
                }
                let moved = matches!(*event, ShellEvent::PromptReady(_));
                self.in_tab(id, |running| running.shell_event(*event))?;
                if moved {
                    self.titles_changed();
                }
            }
        }
        Ok(false)
    }

    /// Runs `action` as if the tab `id` were the visible one, so the same
    /// code serves visible and background tabs. Unknown tabs are ignored.
    pub(crate) fn in_tab(
        &mut self,
        id: TabId,
        action: impl FnOnce(&mut Self) -> Result<(), UiError>,
    ) -> Result<(), UiError> {
        if self.tab.id == id {
            return action(self);
        }
        let Some(index) = self.others.iter().position(|tab| tab.id == id) else {
            return Ok(());
        };
        self.swap_with(index);
        let result = action(self);
        self.swap_with(index);
        result
    }

    fn swap_with(&mut self, index: usize) {
        if let Some(other) = self.others.get_mut(index) {
            std::mem::swap(&mut self.tab, other);
        }
    }

    fn call_attention(&mut self, id: TabId) {
        // What happens in a pane of the tab being looked at is already seen.
        let group = self.tab.group;
        let hidden = self.others.iter_mut().find(|tab| tab.id == id && tab.group != group);
        if let Some(tab) = hidden {
            tab.attention = true;
            self.request_redraw();
        }
    }

    /// A title or a directory changed: refresh the window title and the bar.
    pub(super) fn titles_changed(&mut self) {
        self.show_title();
        if self.bar_visible() {
            self.request_redraw();
        }
    }
}

/// Which of the `others` takes the place of a closed terminal that was at
/// `position` among all: another pane of its tab if there is one, else the
/// tab to the right, and the one to the left after the last.
fn successor_of(group: TabGroup, position: usize, others: &[TabGroup]) -> usize {
    let right = position.min(others.len().saturating_sub(1));
    let left = position.saturating_sub(1);
    if others.get(right) != Some(&group) && others.get(left) == Some(&group) {
        left
    } else {
        right
    }
}

/// Where things move when the tab at `index` replaces the one at `position`
/// (both counted over all tabs, and different): the place of the chosen tab
/// among the others, and where the replaced one goes once that is removed.
fn switch_slots(position: usize, index: usize) -> (usize, usize) {
    if index < position {
        (index, position - 1)
    } else {
        (index - 1, position)
    }
}

#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tests;
