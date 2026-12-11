//! The panes of a tab: several terminals sharing the window, side by side
//! or stacked.

use std::path::PathBuf;

use beerminal_core::screen::{
    pane_areas, panes_fit, Color, GridPoint, GridSize, PaneArea, SplitDirection,
};
use beerminal_core::theme::Palette;

use super::messages::{SPLIT_NO_ROOM, SPLIT_OTHER_DIRECTION};
use super::notice::Notice;
use super::running::Running;
use super::tab::{Tab, TabId};
use crate::error::UiError;

/// The muted color of the theme, for the lines between panes.
const DIVIDER: Color = Color::Indexed(8);

/// What is under a point of the room for terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PaneHit {
    /// The terminal with the keyboard, at this cell of it.
    Focused(GridPoint),
    /// Another pane of the tab.
    Other(TabId),
    /// The line between two panes.
    Divider,
}

impl Running {
    /// The panes of the shown tab, in the order they are laid out.
    fn panes(&self) -> impl Iterator<Item = &Tab> {
        let group = self.tab.group;
        self.ordered_tabs().filter(move |tab| tab.group == group)
    }

    /// Where each pane of the shown tab goes in the room for terminals.
    fn pane_layout(&self) -> Vec<(TabId, PaneArea)> {
        let ids: Vec<TabId> = self.panes().map(|tab| tab.id).collect();
        let areas = pane_areas(self.grid, self.tab.direction, ids.len());
        ids.into_iter().zip(areas).collect()
    }

    /// The size every terminal must have: those of a tab share the room.
    pub(super) fn pane_sizes(&self) -> Vec<(TabId, GridSize)> {
        let mut sizes = Vec::with_capacity(self.others.len() + 1);
        let tabs: Vec<&Tab> = self.ordered_tabs().collect();
        for panes in tabs.chunk_by(|one, next| one.group == next.group) {
            let areas = pane_areas(self.grid, panes[0].direction, panes.len());
            sizes.extend(panes.iter().zip(areas).map(|(pane, area)| (pane.id, area.size)));
        }
        sizes
    }

    /// Opens another terminal next to the current one, in the same tab and
    /// directory, and gives it the keyboard.
    pub(super) fn split(&mut self, direction: SplitDirection) -> Result<(), UiError> {
        let refusal = self.split_refusal(direction);
        if let Some(reason) = refusal {
            self.tab.notice = Some(Notice::info(reason.to_owned()));
            self.request_redraw();
            return Ok(());
        }
        self.split_in(direction, self.tab.cwd.clone())
    }

    /// Why the shown tab cannot get another pane in `direction`, if so.
    fn split_refusal(&self, direction: SplitDirection) -> Option<&'static str> {
        let count = self.panes().count();
        if count > 1 && self.tab.direction != direction {
            Some(SPLIT_OTHER_DIRECTION)
        } else if !panes_fit(self.grid, direction, count + 1) {
            Some(SPLIT_NO_ROOM)
        } else {
            None
        }
    }

    /// Reopens the panes a tab had after its first, one per directory; those
    /// the window has no room for now are left out.
    pub(super) fn restore_panes(
        &mut self,
        direction: SplitDirection,
        directories: Vec<PathBuf>,
    ) -> Result<(), UiError> {
        for directory in directories {
            if self.split_refusal(direction).is_none() {
                self.split_in(direction, Some(directory))?;
            }
        }
        Ok(())
    }

    fn split_in(
        &mut self,
        direction: SplitDirection,
        directory: Option<PathBuf>,
    ) -> Result<(), UiError> {
        let count = self.panes().count();
        let place = self.panes().position(|pane| pane.id == self.tab.id).unwrap_or(0) + 1;
        let areas = pane_areas(self.grid, direction, count + 1);
        let size = areas.get(place).map_or(self.grid, |area| area.size);
        let mut pane = self.spawn_tab(directory.filter(|path| path.is_dir()), size)?;
        let group = self.tab.group;
        pane.group = group;
        for tab in self.all_tabs().filter(|tab| tab.group == group) {
            tab.direction = direction;
        }
        pane.direction = direction;
        self.show_new(pane)
    }

    /// Moves the keyboard `steps` panes forward in the shown tab (negative:
    /// back), going round.
    pub(super) fn cycle_pane(&mut self, steps: isize) -> Result<(), UiError> {
        let group = self.tab.group;
        let places: Vec<usize> = self
            .ordered_tabs()
            .enumerate()
            .filter(|(_, tab)| tab.group == group)
            .map(|(place, _)| place)
            .collect();
        let current = places.iter().position(|place| *place == self.position).unwrap_or(0);
        let target = (current as isize + steps).rem_euclid(places.len() as isize) as usize;
        self.focus_at(places[target])
    }

    /// Gives the keyboard to the terminal `id`. Unknown ones are ignored.
    pub(super) fn focus_pane(&mut self, id: TabId) -> Result<(), UiError> {
        let place = self.ordered_tabs().position(|tab| tab.id == id);
        place.map_or(Ok(()), |place| self.focus_at(place))
    }

    /// What is at `point` of the room for terminals. While a selection is
    /// dragged it stays in the terminal it began in.
    pub(super) fn pane_at(&self, point: GridPoint, dragging: bool) -> PaneHit {
        let layout = self.pane_layout();
        let Some((_, own)) = layout.iter().find(|(id, _)| *id == self.tab.id) else {
            return PaneHit::Focused(point);
        };
        if dragging || own.contains(point) {
            return PaneHit::Focused(own.nearest(point));
        }
        let other = layout.iter().find(|(_, area)| area.contains(point));
        other.map_or(PaneHit::Divider, |(id, _)| PaneHit::Other(*id))
    }

    /// With several panes, draws them all into the shared body and says so;
    /// the one with the keyboard has been refreshed already.
    pub(super) fn draw_panes(&mut self, palette: &Palette) -> Result<bool, UiError> {
        let layout = self.pane_layout();
        if layout.len() < 2 {
            return Ok(false);
        }
        self.body.reset(self.grid);
        let (focused, direction) = (self.tab.id, self.tab.direction);
        for (id, area) in &layout {
            if *id == focused {
                self.body.place(&self.tab.snapshot, *area, true);
            } else if let Some(pane) = self.others.iter_mut().find(|pane| pane.id == *id) {
                pane.refresh(false, &[], None, palette)?;
                // What only the pane with the keyboard shows.
                pane.snapshot.cursor = None;
                self.body.place(&pane.snapshot, *area, false);
            }
        }
        let areas: Vec<PaneArea> = layout.into_iter().map(|(_, area)| area).collect();
        self.body.divide(&areas, direction, DIVIDER);
        Ok(true)
    }
}
