//! How the terminals of a tab share its room: each split halves a place in
//! two, side by side or stacked, with a line of one cell between them.

use super::cell::Cell;
use super::color::Color;
use super::geometry::{GridPoint, GridSize};
use super::panes::{PaneArea, SplitDirection};
use super::snapshot::ScreenSnapshot;

/// The first half takes this many thousandths of a place split in two.
pub const EVEN_SPLIT: u16 = 500;

/// The panes of a tab: one, or a place split in two, each half a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneTree<T> {
    Leaf(T),
    Split(Box<PaneSplit<T>>),
}

/// A place shared by two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneSplit<T> {
    pub direction: SplitDirection,
    /// Thousandths of the room that the first half takes.
    pub permille: u16,
    pub first: PaneTree<T>,
    pub second: PaneTree<T>,
}

/// The line between the two halves of a split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Divider {
    /// Of the split: side by side, the line is vertical.
    pub direction: SplitDirection,
    /// Its first cell.
    pub origin: GridPoint,
    /// How many cells long it is.
    pub length: u16,
}

impl Divider {
    #[must_use]
    pub fn contains(&self, point: GridPoint) -> bool {
        let (along, across, start, fixed) = match self.direction {
            SplitDirection::SideBySide => (point.row, point.col, self.origin.row, self.origin.col),
            SplitDirection::Stacked => (point.col, point.row, self.origin.col, self.origin.row),
        };
        across == fixed && along >= start && along - start < self.length
    }
}

/// The two halves of `area` split in `direction`, the first taking
/// `permille` of the cells left by the line between them.
#[must_use]
pub fn halves(area: PaneArea, direction: SplitDirection, permille: u16) -> (PaneArea, PaneArea) {
    let length = length_of(area.size, direction);
    let usable = length.saturating_sub(1);
    let wanted = (u32::from(usable) * u32::from(permille.min(1000)) + 500) / 1000;
    let first = u16::try_from(wanted).unwrap_or(usable).clamp(1, usable.saturating_sub(1).max(1));
    let second = usable.saturating_sub(first).max(1);
    let part = |start: u16, length: u16| match direction {
        SplitDirection::SideBySide => PaneArea {
            origin: GridPoint { col: area.origin.col.saturating_add(start), row: area.origin.row },
            size: GridSize { cols: length, rows: area.size.rows },
        },
        SplitDirection::Stacked => PaneArea {
            origin: GridPoint { col: area.origin.col, row: area.origin.row.saturating_add(start) },
            size: GridSize { cols: area.size.cols, rows: length },
        },
    };
    (part(0, first), part(first.saturating_add(1), second))
}

/// Whether `area` can be split in `direction` into two panes worth having.
#[must_use]
pub fn can_halve(area: PaneArea, direction: SplitDirection) -> bool {
    let minimum = length_of(PaneArea::MIN, direction);
    length_of(area.size, direction) > 2 * minimum
}

fn length_of(size: GridSize, direction: SplitDirection) -> u16 {
    match direction {
        SplitDirection::SideBySide => size.cols,
        SplitDirection::Stacked => size.rows,
    }
}

impl<T> PaneTree<T> {
    /// The panes, in the order they are laid out: left to right, top to bottom.
    pub fn leaves(&self) -> Vec<&T> {
        let mut leaves = Vec::new();
        self.walk(&mut |leaf| leaves.push(leaf));
        leaves
    }

    fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a T)) {
        match self {
            Self::Leaf(leaf) => visit(leaf),
            Self::Split(split) => {
                split.first.walk(visit);
                split.second.walk(visit);
            }
        }
    }

    /// The first pane of all.
    pub fn first_leaf(&self) -> &T {
        match self {
            Self::Leaf(leaf) => leaf,
            Self::Split(split) => split.first.first_leaf(),
        }
    }

    /// Where each pane goes when the tree takes `area`.
    pub fn areas(&self, area: PaneArea) -> Vec<(&T, PaneArea)> {
        let mut areas = Vec::new();
        self.lay_out(area, &mut |leaf, area| areas.push((leaf, area)), &mut |_| {});
        areas
    }

    /// The lines between panes when the tree takes `area`, numbered as
    /// [`PaneTree::drag`] counts them.
    pub fn dividers(&self, area: PaneArea) -> Vec<Divider> {
        let mut dividers = Vec::new();
        self.lay_out(area, &mut |_, _| {}, &mut |divider| dividers.push(divider));
        dividers
    }

    fn lay_out<'a>(
        &'a self,
        area: PaneArea,
        leaf: &mut impl FnMut(&'a T, PaneArea),
        line: &mut impl FnMut(Divider),
    ) {
        match self {
            Self::Leaf(pane) => leaf(pane, area),
            Self::Split(split) => {
                let (first, second) = halves(area, split.direction, split.permille);
                line(divider_between(area, second, split.direction));
                split.first.lay_out(first, leaf, line);
                split.second.lay_out(second, leaf, line);
            }
        }
    }

    /// Moves the line `divider` (as [`PaneTree::dividers`] numbers them) to
    /// `point`, as near as the smallest pane allows. Says whether it moved.
    pub fn drag(&mut self, divider: usize, area: PaneArea, point: GridPoint) -> bool {
        let mut next = 0;
        self.drag_from(divider, &mut next, area, point)
    }

    fn drag_from(
        &mut self,
        wanted: usize,
        next: &mut usize,
        area: PaneArea,
        point: GridPoint,
    ) -> bool {
        let Self::Split(split) = self else { return false };
        let (first, second) = halves(area, split.direction, split.permille);
        if *next == wanted {
            let Some(permille) = permille_at(area, split.direction, point) else { return false };
            let moved = halves(area, split.direction, permille).0 != first;
            if moved {
                split.permille = permille;
            }
            return moved;
        }
        *next += 1;
        split.first.drag_from(wanted, next, first, point)
            || split.second.drag_from(wanted, next, second, point)
    }

    /// The same tree with what `convert` makes of each pane; those it
    /// drops leave their place to their neighbour. `None` if none is left.
    pub fn filter_map<U>(&self, convert: &mut impl FnMut(&T) -> Option<U>) -> Option<PaneTree<U>> {
        match self {
            Self::Leaf(leaf) => convert(leaf).map(PaneTree::Leaf),
            Self::Split(split) => {
                let first = split.first.filter_map(convert);
                let second = split.second.filter_map(convert);
                match (first, second) {
                    (Some(first), Some(second)) => Some(PaneTree::Split(Box::new(PaneSplit {
                        direction: split.direction,
                        permille: split.permille,
                        first,
                        second,
                    }))),
                    (one, other) => one.or(other),
                }
            }
        }
    }
}

impl<T: PartialEq> PaneTree<T> {
    /// Whether `pane` is one of the tree's.
    pub fn contains(&self, pane: &T) -> bool {
        self.leaves().contains(&pane)
    }

    /// The tree with the place of `target` split in two: `target` keeps the
    /// first `permille` and `new` takes the rest. Unchanged, and `new`
    /// lost, if `target` is not in it.
    #[must_use]
    pub fn with_split(self, target: &T, direction: SplitDirection, permille: u16, new: T) -> Self {
        let mut new = Some(new);
        self.split_at(target, direction, permille, &mut new)
    }

    fn split_at(
        self,
        target: &T,
        direction: SplitDirection,
        permille: u16,
        new: &mut Option<T>,
    ) -> Self {
        match self {
            Self::Leaf(leaf) if leaf == *target => match new.take() {
                Some(second) => Self::Split(Box::new(PaneSplit {
                    direction,
                    permille,
                    first: Self::Leaf(leaf),
                    second: Self::Leaf(second),
                })),
                None => Self::Leaf(leaf),
            },
            Self::Leaf(leaf) => Self::Leaf(leaf),
            Self::Split(split) => {
                let PaneSplit { direction: own, permille: share, first, second } = *split;
                let first = first.split_at(target, direction, permille, new);
                let second = second.split_at(target, direction, permille, new);
                Self::Split(Box::new(PaneSplit { direction: own, permille: share, first, second }))
            }
        }
    }

    /// The tree without the pane `gone`: its neighbour takes its place.
    /// `None` if it was the only one.
    #[must_use]
    pub fn without(self, gone: &T) -> Option<Self> {
        match self {
            Self::Leaf(leaf) => (leaf != *gone).then_some(Self::Leaf(leaf)),
            Self::Split(split) => {
                let PaneSplit { direction, permille, first, second } = *split;
                match (first.without(gone), second.without(gone)) {
                    (Some(first), Some(second)) => Some(Self::Split(Box::new(PaneSplit {
                        direction,
                        permille,
                        first,
                        second,
                    }))),
                    (one, other) => one.or(other),
                }
            }
        }
    }
}

/// The line that separates `second` from the half before it in `area`.
fn divider_between(area: PaneArea, second: PaneArea, direction: SplitDirection) -> Divider {
    match direction {
        SplitDirection::SideBySide => Divider {
            direction,
            origin: GridPoint { col: second.origin.col.saturating_sub(1), row: area.origin.row },
            length: area.size.rows,
        },
        SplitDirection::Stacked => Divider {
            direction,
            origin: GridPoint { col: area.origin.col, row: second.origin.row.saturating_sub(1) },
            length: area.size.cols,
        },
    }
}

/// The share of the first half that puts the line of a split of `area` at
/// `point`, or as near as two panes worth having allow. `None` if `area`
/// has no room for them.
fn permille_at(area: PaneArea, direction: SplitDirection, point: GridPoint) -> Option<u16> {
    let (position, start) = match direction {
        SplitDirection::SideBySide => (point.col, area.origin.col),
        SplitDirection::Stacked => (point.row, area.origin.row),
    };
    let usable = length_of(area.size, direction).saturating_sub(1);
    let minimum = length_of(PaneArea::MIN, direction);
    if usable < 2 * minimum {
        return None;
    }
    let first = position.saturating_sub(start).clamp(minimum, usable - minimum);
    let permille = (u32::from(first) * 1000 + u32::from(usable) / 2) / u32::from(usable);
    u16::try_from(permille).ok()
}

impl ScreenSnapshot {
    /// Draws `dividers` in the color `line`.
    pub fn divide(&mut self, dividers: &[Divider], line: Color) {
        for divider in dividers {
            let cell = |ch| Cell { ch, fg: line, ..Cell::BLANK };
            let GridPoint { col, row } = divider.origin;
            for step in 0..divider.length {
                match divider.direction {
                    SplitDirection::SideBySide => {
                        self.set(GridPoint { col, row: row.saturating_add(step) }, cell('│'));
                    }
                    SplitDirection::Stacked => {
                        self.set(GridPoint { col: col.saturating_add(step), row }, cell('─'));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "pane_tree_tests.rs"]
mod tests;
