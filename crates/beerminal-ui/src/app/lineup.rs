//! The terminals of the window, in the order they are shown.
//!
//! One of them has the keyboard and lives apart, so that everything else
//! can reach it directly; this keeps the rest and where the shown one goes
//! among them. Nothing here knows what a terminal is: the moves are the
//! same for letters, which is how they are tested.

/// The terminals other than the shown one, left to right, and the place of
/// the shown one among all.
#[derive(Debug)]
pub(super) struct Lineup<T> {
    others: Vec<T>,
    position: usize,
}

impl<T> Lineup<T> {
    /// The lineup of a single terminal.
    pub(super) fn alone() -> Self {
        Self { others: Vec::new(), position: 0 }
    }

    /// The place of the shown terminal, counting all from the left.
    #[cfg(test)]
    pub(super) fn position(&self) -> usize {
        self.position
    }

    pub(super) fn is_alone(&self) -> bool {
        self.others.is_empty()
    }

    pub(super) fn others(&self) -> &[T] {
        &self.others
    }

    pub(super) fn others_mut(&mut self) -> &mut [T] {
        &mut self.others
    }

    /// Every terminal, left to right.
    pub(super) fn in_order<'a>(&'a self, shown: &'a T) -> impl Iterator<Item = &'a T> {
        let (before, after) = self.others.split_at(self.position.min(self.others.len()));
        before.iter().chain(std::iter::once(shown)).chain(after)
    }

    /// Puts `new` right after the shown terminal and shows it instead.
    pub(super) fn add_after(&mut self, shown: &mut T, new: T) {
        let previous = std::mem::replace(shown, new);
        self.others.insert(self.position.min(self.others.len()), previous);
        self.position += 1;
    }

    /// Shows the terminal at `index`, counting all from the left. Returns
    /// whether anything changed: the shown one and unknown ones do nothing.
    pub(super) fn show(&mut self, shown: &mut T, index: usize) -> bool {
        if index == self.position || index > self.others.len() {
            return false;
        }
        let (source, slot) = switch_slots(self.position, index);
        let chosen = self.others.remove(source);
        let previous = std::mem::replace(shown, chosen);
        self.others.insert(slot.min(self.others.len()), previous);
        self.position = index;
        true
    }

    /// Takes the shown terminal out and shows the one that follows it:
    /// another of its tab (as `tab_of` tells) if there is one, else the one
    /// to its right, and the one to its left after the last. `None`, and
    /// nothing changes, if it is the only one.
    pub(super) fn close_shown<G: PartialEq>(
        &mut self,
        shown: &mut T,
        tab_of: impl Fn(&T) -> G,
    ) -> Option<T> {
        if self.others.is_empty() {
            return None;
        }
        let tabs: Vec<G> = self.others.iter().map(&tab_of).collect();
        let next = successor_of(&tab_of(shown), self.position, &tabs);
        let closed = std::mem::replace(shown, self.others.remove(next));
        self.position = next;
        Some(closed)
    }

    /// Takes out the first of the others that `is_it` recognises.
    pub(super) fn close_other(&mut self, is_it: impl Fn(&T) -> bool) -> Option<T> {
        let index = self.others.iter().position(is_it)?;
        let closed = self.others.remove(index);
        if index < self.position {
            self.position -= 1;
        }
        Some(closed)
    }

    /// Exchanges the shown terminal with the first of the others that
    /// `is_it` recognises, leaving the order as it was: done twice, nothing
    /// has changed. Returns the place among the others to undo it with.
    pub(super) fn lend(&mut self, shown: &mut T, is_it: impl Fn(&T) -> bool) -> Option<usize> {
        let index = self.others.iter().position(is_it)?;
        self.take_back(shown, index);
        Some(index)
    }

    /// Undoes [`Self::lend`], given what it returned.
    pub(super) fn take_back(&mut self, shown: &mut T, index: usize) {
        if let Some(other) = self.others.get_mut(index) {
            std::mem::swap(shown, other);
        }
    }
}

/// Which of the `others` takes the place of a closed terminal that was at
/// `position` among all: another pane of its tab if there is one, else the
/// tab to the right, and the one to the left after the last.
fn successor_of<G: PartialEq>(tab: &G, position: usize, others: &[G]) -> usize {
    let right = position.min(others.len().saturating_sub(1));
    let left = position.saturating_sub(1);
    if others.get(right) != Some(tab) && others.get(left) == Some(tab) {
        left
    } else {
        right
    }
}

/// Where things move when the terminal at `index` replaces the one at
/// `position` (both counted over all, and different): the place of the
/// chosen one among the others, and where the replaced one goes once that
/// is removed.
fn switch_slots(position: usize, index: usize) -> (usize, usize) {
    if index < position {
        (index, position - 1)
    } else {
        (index - 1, position)
    }
}

#[cfg(test)]
#[path = "lineup_tests.rs"]
mod tests;
