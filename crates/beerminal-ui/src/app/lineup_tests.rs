//! Tests of the moves tabs and panes make, on plain letters: a terminal is
//! a letter, and its tab is that letter in lower case (`b` and `B` are two
//! panes of one tab).

use super::Lineup;

/// A lineup showing the terminal at `shown` of `all`.
fn lineup(all: &str, shown: usize) -> (char, Lineup<char>) {
    let mut letters = all.chars();
    let mut current = letters.next().unwrap();
    let mut lineup = Lineup::alone();
    for letter in letters {
        lineup.add_after(&mut current, letter);
    }
    lineup.show(&mut current, shown);
    (current, lineup)
}

fn order(shown: char, lineup: &Lineup<char>) -> String {
    lineup.in_order(&shown).collect()
}

fn tab(terminal: &char) -> char {
    terminal.to_ascii_lowercase()
}

#[test]
fn new_terminals_go_right_after_the_shown_one_and_take_the_keyboard() {
    let (mut shown, mut lineup) = lineup("abc", 0);
    lineup.add_after(&mut shown, 'x');
    assert_eq!((shown, lineup.position()), ('x', 1));
    assert_eq!(order(shown, &lineup), "axbc");
}

#[test]
fn switching_never_changes_the_order() {
    for start in 0..4 {
        for target in 0..4 {
            let (mut shown, mut lineup) = lineup("abcd", start);
            assert_eq!(lineup.show(&mut shown, target), start != target);
            assert_eq!(shown, ['a', 'b', 'c', 'd'][target]);
            assert_eq!(lineup.position(), target);
            assert_eq!(order(shown, &lineup), "abcd", "{start} -> {target}");
        }
    }
    let (mut shown, mut lineup) = lineup("abcd", 1);
    assert!(!lineup.show(&mut shown, 9), "unknown places are ignored");
    assert_eq!(order(shown, &lineup), "abcd");
}

#[test]
fn a_closed_pane_leaves_the_keyboard_in_its_own_tab_when_it_can() {
    // a [b B] c, closing the first b: the other one, to its right.
    let (mut shown, mut panes) = lineup("abBc", 1);
    assert_eq!(panes.close_shown(&mut shown, tab), Some('b'));
    assert_eq!((shown, order(shown, &panes).as_str()), ('B', "aBc"));

    // Closing the second: the first one, to its left, not c.
    let (mut shown, mut panes) = lineup("abBc", 2);
    assert_eq!(panes.close_shown(&mut shown, tab), Some('B'));
    assert_eq!((shown, order(shown, &panes).as_str()), ('b', "abc"));
}

#[test]
fn a_closed_tab_gives_way_to_the_one_on_its_right_or_the_last_one() {
    let (mut shown, mut tabs) = lineup("abc", 1);
    assert_eq!(tabs.close_shown(&mut shown, tab), Some('b'));
    assert_eq!((shown, order(shown, &tabs).as_str()), ('c', "ac"));

    assert_eq!(tabs.close_shown(&mut shown, tab), Some('c'));
    assert_eq!((shown, order(shown, &tabs).as_str()), ('a', "a"));

    assert_eq!(tabs.close_shown(&mut shown, tab), None, "the only one stays");
    assert!(tabs.is_alone());
    assert_eq!(shown, 'a');
}

#[test]
fn closing_another_terminal_keeps_the_shown_one_in_its_place() {
    for (closed, left) in [('a', "bcd"), ('d', "abc")] {
        let (shown, mut tabs) = lineup("abcd", 2);
        assert_eq!(tabs.close_other(|terminal| *terminal == closed), Some(closed));
        assert_eq!(shown, 'c');
        assert_eq!(order(shown, &tabs), left);
    }
    let (shown, mut tabs) = lineup("abcd", 2);
    assert_eq!(tabs.close_other(|terminal| *terminal == 'z'), None);
    assert_eq!(order(shown, &tabs), "abcd");
}

#[test]
fn lending_the_keyboard_and_taking_it_back_changes_nothing() {
    let (mut shown, mut tabs) = lineup("abcd", 1);
    let lent = tabs.lend(&mut shown, |terminal| *terminal == 'd').unwrap();
    assert_eq!(shown, 'd');
    tabs.take_back(&mut shown, lent);
    assert_eq!((shown, order(shown, &tabs).as_str()), ('b', "abcd"));
    assert_eq!(tabs.lend(&mut shown, |terminal| *terminal == 'z'), None);
}
