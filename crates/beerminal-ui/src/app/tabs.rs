//! Opening, closing and switching tabs, and routing events to them.

use beerminal_core::ports::SessionEvent;
use beerminal_core::screen::{sanitize_title, TabBarHit, TabLabel};
use beerminal_core::shell::ShellEvent;

use super::mouse::MouseState;
use super::running::Running;
use super::tab::{Tab, TabId, TabRequest};
use crate::error::UiError;

impl Running {
    /// Whether the row of tabs is shown: only when there is a choice.
    pub(super) fn bar_visible(&self) -> bool {
        self.settings.config.tab_bar_always || !self.others.is_empty()
    }

    pub(super) fn tab_count(&self) -> usize {
        self.others.len() + 1
    }

    /// Every tab, in no particular order.
    pub(super) fn all_tabs(&mut self) -> impl Iterator<Item = &mut Tab> {
        std::iter::once(&mut self.tab).chain(self.others.iter_mut())
    }

    /// The tabs as the bar shows them, left to right.
    pub(super) fn ordered_tabs(&self) -> impl Iterator<Item = &Tab> {
        let (before, after) = self.others.split_at(self.position.min(self.others.len()));
        before.iter().chain(std::iter::once(&self.tab)).chain(after)
    }

    pub(super) fn tab_labels(&self) -> Vec<TabLabel> {
        self.ordered_tabs()
            .map(|tab| TabLabel {
                title: tab.label(),
                active: tab.id == self.tab.id,
                attention: tab.attention,
            })
            .collect()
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
        let grid = self.terminal_grid();
        let palette = self.palette().clone();
        let tab = self.tab_factory.open(TabRequest {
            settings: &self.settings,
            palette: &palette,
            grid,
            cell: self.renderer.layout().cell,
            ai_provider: self.ai_provider.clone(),
            working_directory,
        })?;
        let previous = std::mem::replace(&mut self.tab, tab);
        self.others.insert(self.position.min(self.others.len()), previous);
        self.position += 1;
        self.tab_shown()
    }

    /// Shows the tab at `index`, counting from the left. Unknown ones are ignored.
    pub(super) fn select_tab(&mut self, index: usize) -> Result<(), UiError> {
        if index == self.position || index >= self.tab_count() {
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
        let count = self.tab_count() as isize;
        let target = (self.position as isize + steps).rem_euclid(count);
        self.select_tab(target as usize)
    }

    /// Removes the tab `id` (its shell ended, or the user dismissed it).
    /// Returns `true` when it was the last one and the window must close.
    pub(super) fn close_tab(&mut self, id: TabId) -> Result<bool, UiError> {
        if self.tab.id == id {
            if self.others.is_empty() {
                return Ok(true);
            }
            // The tab to the right takes its place; the last one yields to the left.
            let next = self.position.min(self.others.len() - 1);
            self.tab = self.others.remove(next);
            self.position = next;
        } else if let Some(index) = self.others.iter().position(|tab| tab.id == id) {
            self.others.remove(index);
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
                let id = self.ordered_tabs().nth(index).map(|tab| tab.id);
                if let Some(id) = id {
                    self.dismiss_tab(id)?;
                }
            }
            (Some(TabBarHit::Tab(index)), false) => self.select_tab(index)?,
            (Some(TabBarHit::NewTab), false) => self.new_tab()?,
            (Some(TabBarHit::NewTab), true) | (None, _) => {}
        }
        Ok(())
    }

    /// The visible tab or the set of tabs changed: adjust the window to it.
    fn tab_shown(&mut self) -> Result<(), UiError> {
        self.tab.attention = false;
        self.tab.content_seen();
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
            SessionEvent::ContentChanged if active => {
                self.tab.content_seen();
                self.request_redraw();
            }
            // Tabs that are not visible are drawn when they are shown; until
            // then they have nothing more to announce.
            SessionEvent::ContentChanged => {}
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

    /// Reopens the tabs that were open last time, after the first one.
    pub(super) fn restore_tabs(
        &mut self,
        directories: Vec<std::path::PathBuf>,
    ) -> Result<(), UiError> {
        for directory in directories {
            self.open_tab(Some(directory))?;
        }
        self.select_tab(0)
    }

    /// Remembers the open tabs for the next launch, if the user wants that.
    pub(crate) fn save_state(&self) {
        if self.settings.config.restore_session {
            let directories: Vec<_> =
                self.ordered_tabs().filter_map(|tab| tab.cwd.clone()).collect();
            self.window_state.save(&directories);
        }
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
        if let Some(tab) = self.others.iter_mut().find(|tab| tab.id == id) {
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
mod tests {
    use super::switch_slots;

    /// The same moves `select_tab` makes, on plain letters.
    fn select(shown: &mut char, others: &mut Vec<char>, position: &mut usize, index: usize) {
        let (source, slot) = switch_slots(*position, index);
        let previous = std::mem::replace(shown, others.remove(source));
        others.insert(slot, previous);
        *position = index;
    }

    fn order(shown: char, others: &[char], position: usize) -> String {
        let (before, after) = others.split_at(position);
        before.iter().chain([&shown]).chain(after).collect()
    }

    #[test]
    fn switching_tabs_never_changes_their_order() {
        for start in 0..4 {
            for target in (0..4).filter(|target| *target != start) {
                let all = ['a', 'b', 'c', 'd'];
                let mut shown = all[start];
                let mut others: Vec<char> =
                    all.iter().copied().filter(|tab| *tab != shown).collect();
                let mut position = start;
                select(&mut shown, &mut others, &mut position, target);
                assert_eq!(shown, all[target]);
                assert_eq!(order(shown, &others, position), "abcd", "{start} -> {target}");
            }
        }
    }
}
