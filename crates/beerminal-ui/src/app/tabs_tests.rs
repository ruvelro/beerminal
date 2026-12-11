//! Tests of the moves tabs and panes make.

use super::{successor_of, switch_slots, TabGroup};

#[test]
fn a_closed_pane_leaves_the_keyboard_in_its_own_tab_when_it_can() {
    let (a, b, c) = (TabGroup::for_tests(1), TabGroup::for_tests(2), TabGroup::for_tests(3));
    // a [b b] c, closing the first b: the other b, to its right.
    assert_eq!(successor_of(b, 1, &[a, b, c]), 1);
    // Closing the second b: the first one, to its left, not c.
    assert_eq!(successor_of(b, 2, &[a, b, c]), 1);
    // A tab with one pane: the tab to the right; after the last, the left.
    assert_eq!(successor_of(b, 1, &[a, c]), 1);
    assert_eq!(successor_of(c, 2, &[a, b]), 1);
}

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
            let mut others: Vec<char> = all.iter().copied().filter(|tab| *tab != shown).collect();
            let mut position = start;
            select(&mut shown, &mut others, &mut position, target);
            assert_eq!(shown, all[target]);
            assert_eq!(order(shown, &others, position), "abcd", "{start} -> {target}");
        }
    }
}
