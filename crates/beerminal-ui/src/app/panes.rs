//! The panes of a tab: several terminals sharing the window, each split
//! halving the place of one of them.

use std::path::PathBuf;

use beerminal_core::screen::{
    can_halve, halves, Color, GridPoint, GridSize, PaneArea, PaneTree, SplitDirection, EVEN_SPLIT,
};
use beerminal_core::theme::Palette;

use super::messages::SPLIT_NO_ROOM;
use super::notice::Notice;
use super::running::Running;
use super::tab::{TabGroup, TabId};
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
    /// A line between panes: which one, and of what kind of split.
    Divider(usize, SplitDirection),
}

impl Running {
    /// The whole room for terminals.
    fn room(&self) -> PaneArea {
        PaneArea { origin: GridPoint { col: 0, row: 0 }, size: self.grid }
    }

    /// How the tab `group` is split, if it has more than one pane.
    pub(super) fn tree_of(&self, group: TabGroup) -> Option<&PaneTree<TabId>> {
        self.layouts.iter().find(|(owner, _)| *owner == group).map(|(_, tree)| tree)
    }

    /// Where each pane of the shown tab goes in the room for terminals.
    fn pane_layout(&self) -> Vec<(TabId, PaneArea)> {
        match self.tree_of(self.tab.group) {
            Some(tree) => {
                tree.areas(self.room()).into_iter().map(|(id, area)| (*id, area)).collect()
            }
            None => vec![(self.tab.id, self.room())],
        }
    }

    /// The size every terminal must have: those of a tab share the room.
    pub(super) fn pane_sizes(&self) -> Vec<(TabId, GridSize)> {
        let split = self.layouts.iter().flat_map(|(_, tree)| tree.areas(self.room()));
        let mut sizes: Vec<(TabId, GridSize)> = split.map(|(id, area)| (*id, area.size)).collect();
        let alone: Vec<TabId> = self
            .ordered_tabs()
            .filter(|tab| self.tree_of(tab.group).is_none())
            .map(|tab| tab.id)
            .collect();
        sizes.extend(alone.into_iter().map(|id| (id, self.grid)));
        sizes
    }

    /// Splits the place of the current terminal in two and opens another
    /// in the new half, in the same directory, with the keyboard.
    pub(super) fn split(&mut self, direction: SplitDirection) -> Result<(), UiError> {
        if !self.can_split(direction) {
            self.tab.notice = Some(Notice::info(SPLIT_NO_ROOM.to_owned()));
            self.request_redraw();
            return Ok(());
        }
        self.split_in(direction, EVEN_SPLIT, self.tab.cwd.clone())
    }

    /// Whether the current terminal has room for another next to it.
    pub(super) fn can_split(&self, direction: SplitDirection) -> bool {
        self.focused_area().is_some_and(|area| can_halve(area, direction))
    }

    fn focused_area(&self) -> Option<PaneArea> {
        let layout = self.pane_layout();
        layout.into_iter().find(|(id, _)| *id == self.tab.id).map(|(_, area)| area)
    }

    /// Like [`Running::split`], with the current terminal keeping
    /// `permille` of its place and the new one starting in `directory`.
    pub(super) fn split_in(
        &mut self,
        direction: SplitDirection,
        permille: u16,
        directory: Option<PathBuf>,
    ) -> Result<(), UiError> {
        let area = self.focused_area().unwrap_or_else(|| self.room());
        let (_, place) = halves(area, direction, permille);
        let mut pane = self.spawn_tab(directory, place.size)?;
        let group = self.tab.group;
        pane.group = group;
        let tree = self.take_tree(group).unwrap_or(PaneTree::Leaf(self.tab.id));
        self.layouts.push((group, tree.with_split(&self.tab.id, direction, permille, pane.id)));
        self.show_new(pane)
    }

    fn take_tree(&mut self, group: TabGroup) -> Option<PaneTree<TabId>> {
        let index = self.layouts.iter().position(|(owner, _)| *owner == group)?;
        Some(self.layouts.swap_remove(index).1)
    }

    /// The terminal `id` of the tab `group` is gone: its neighbour takes
    /// its place.
    pub(super) fn pane_closed(&mut self, group: TabGroup, id: TabId) {
        let rest = self.take_tree(group).and_then(|tree| tree.without(&id));
        if let Some(tree @ PaneTree::Split(_)) = rest {
            self.layouts.push((group, tree));
        }
    }

    /// Moves the keyboard `steps` panes forward in the shown tab (negative:
    /// back), going round.
    pub(super) fn cycle_pane(&mut self, steps: isize) -> Result<(), UiError> {
        let panes: Vec<TabId> = self.pane_layout().into_iter().map(|(id, _)| id).collect();
        let current = panes.iter().position(|id| *id == self.tab.id).unwrap_or(0);
        let target = (current as isize + steps).rem_euclid(panes.len() as isize) as usize;
        self.focus_pane(panes[target])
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
        if let Some((id, _)) = layout.iter().find(|(_, area)| area.contains(point)) {
            return PaneHit::Other(*id);
        }
        let dividers = self.tree_of(self.tab.group).map(|tree| tree.dividers(self.room()));
        let line = dividers.iter().flatten().enumerate().find(|(_, line)| line.contains(point));
        // Between panes there are only lines.
        line.map_or(PaneHit::Focused(own.nearest(point)), |(index, line)| {
            PaneHit::Divider(index, line.direction)
        })
    }

    /// Moves the line `divider` of the shown tab to `point`.
    pub(super) fn drag_divider(&mut self, divider: usize, point: GridPoint) -> Result<(), UiError> {
        let (group, room) = (self.tab.group, self.room());
        let tree = self.layouts.iter_mut().find(|(owner, _)| *owner == group);
        if tree.is_some_and(|(_, tree)| tree.drag(divider, room, point)) {
            self.renderer.invalidate();
            self.fit_grid()?;
        }
        Ok(())
    }

    /// Scrolls the pane `id` without giving it the keyboard.
    pub(super) fn scroll_pane(&mut self, id: TabId, lines: i32) {
        if let Some(pane) = self.lineup.others().iter().find(|pane| pane.id == id) {
            pane.session.scroll(beerminal_core::ports::ScrollRequest::Lines(lines));
            self.request_redraw();
        }
    }

    /// With several panes, draws them all into the shared body and says so;
    /// the one with the keyboard has been refreshed already.
    pub(super) fn draw_panes(&mut self, palette: &Palette) -> Result<bool, UiError> {
        let layout = self.pane_layout();
        if layout.len() < 2 {
            return Ok(false);
        }
        self.body.reset(self.grid);
        let focused = self.tab.id;
        for (id, area) in &layout {
            if *id == focused {
                self.body.place(&self.tab.snapshot, *area, true);
            } else if let Some(pane) =
                self.lineup.others_mut().iter_mut().find(|pane| pane.id == *id)
            {
                pane.refresh(false, &[], None, palette)?;
                // What only the pane with the keyboard shows.
                pane.snapshot.cursor = None;
                self.body.place(&pane.snapshot, *area, false);
            }
        }
        let room = self.room();
        let dividers = self.tree_of(self.tab.group).map(|tree| tree.dividers(room));
        self.body.divide(&dividers.unwrap_or_default(), DIVIDER);
        Ok(true)
    }
}
