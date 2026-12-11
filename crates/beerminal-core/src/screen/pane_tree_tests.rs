//! Tests of the tree of panes.

use super::*;

const SIDE: SplitDirection = SplitDirection::SideBySide;
const STACK: SplitDirection = SplitDirection::Stacked;

fn room(cols: u16, rows: u16) -> PaneArea {
    PaneArea { origin: GridPoint { col: 0, row: 0 }, size: GridSize { cols, rows } }
}

fn places(tree: &PaneTree<char>, area: PaneArea) -> Vec<(char, u16, u16, u16, u16)> {
    tree.areas(area)
        .into_iter()
        .map(|(pane, area)| {
            (*pane, area.origin.col, area.origin.row, area.size.cols, area.size.rows)
        })
        .collect()
}

/// a | (b over c)
fn three() -> PaneTree<char> {
    PaneTree::Leaf('a')
        .with_split(&'a', SIDE, EVEN_SPLIT, 'b')
        .with_split(&'b', STACK, EVEN_SPLIT, 'c')
}

#[test]
fn a_place_is_halved_with_a_line_between_the_halves() {
    let tree = PaneTree::Leaf('a').with_split(&'a', SIDE, EVEN_SPLIT, 'b');
    assert_eq!(places(&tree, room(81, 24)), [('a', 0, 0, 40, 24), ('b', 41, 0, 40, 24)]);
    let lines = tree.dividers(room(81, 24));
    assert_eq!(
        lines,
        [Divider { direction: SIDE, origin: GridPoint { col: 40, row: 0 }, length: 24 }]
    );
    assert!(lines[0].contains(GridPoint { col: 40, row: 23 }));
    assert!(!lines[0].contains(GridPoint { col: 41, row: 3 }));
}

#[test]
fn directions_can_be_mixed() {
    let tree = three();
    assert_eq!(tree.leaves(), [&'a', &'b', &'c']);
    assert_eq!(
        places(&tree, room(81, 25)),
        [('a', 0, 0, 40, 25), ('b', 41, 0, 40, 12), ('c', 41, 13, 40, 12)]
    );
    let lines = tree.dividers(room(81, 25));
    assert_eq!(
        lines[1],
        Divider { direction: STACK, origin: GridPoint { col: 41, row: 12 }, length: 40 }
    );
    // Splitting something that is not there changes nothing.
    assert_eq!(three().with_split(&'z', SIDE, EVEN_SPLIT, 'd'), three());
}

#[test]
fn a_closed_pane_leaves_its_place_to_its_neighbour() {
    let tree = three().without(&'b').unwrap();
    assert_eq!(places(&tree, room(81, 25)), [('a', 0, 0, 40, 25), ('c', 41, 0, 40, 25)]);
    let tree = tree.without(&'a').unwrap();
    assert_eq!(tree, PaneTree::Leaf('c'));
    assert_eq!(tree.without(&'c'), None);
}

#[test]
fn a_line_is_dragged_as_far_as_the_smallest_pane_allows() {
    let area = room(81, 25);
    let mut tree = three();
    assert!(tree.drag(0, area, GridPoint { col: 30, row: 5 }));
    assert_eq!(places(&tree, area)[0], ('a', 0, 0, 30, 25));
    assert_eq!(tree.dividers(area)[0].origin.col, 30, "the line is where the pointer is");
    assert!(!tree.drag(0, area, GridPoint { col: 30, row: 9 }), "already there");

    assert!(tree.drag(0, area, GridPoint { col: 2, row: 5 }));
    assert_eq!(places(&tree, area)[0].3, PaneArea::MIN.cols);
    assert!(tree.drag(0, area, GridPoint { col: 200, row: 5 }));
    assert_eq!(places(&tree, area)[1].3, PaneArea::MIN.cols);

    // The second line, inside the right half.
    assert!(tree.drag(1, area, GridPoint { col: 70, row: 18 }));
    assert_eq!(tree.dividers(area)[1].origin.row, 18);
    assert!(!tree.drag(7, area, GridPoint { col: 1, row: 1 }), "no such line");
}

#[test]
fn only_places_with_room_for_two_can_be_split() {
    assert!(can_halve(room(41, 9), SIDE));
    assert!(!can_halve(room(40, 9), SIDE));
    assert!(can_halve(room(41, 9), STACK));
    assert!(!can_halve(room(41, 8), STACK));
    // Shrunk afterwards, both halves still get a place.
    let (first, second) = halves(room(2, 9), SIDE, EVEN_SPLIT);
    assert_eq!((first.size.cols, second.size.cols), (1, 1));
}

#[test]
fn a_tree_is_converted_pane_by_pane() {
    let named = three().filter_map(&mut |pane| (*pane != 'b').then(|| pane.to_string()));
    let expected = PaneTree::Leaf("a".to_owned()).with_split(
        &"a".to_owned(),
        SIDE,
        EVEN_SPLIT,
        "c".to_owned(),
    );
    assert_eq!(named, Some(expected));
    assert_eq!(three().filter_map(&mut |_| None::<u8>), None);
    assert_eq!(three().first_leaf(), &'a');
}

#[test]
fn lines_are_drawn_between_panes() {
    let area = room(41, 9);
    let mut out = ScreenSnapshot::new(area.size);
    out.divide(&three().dividers(area), Color::Foreground);
    assert_eq!(out.cell(GridPoint { col: 20, row: 8 }).unwrap().ch, '│');
    assert_eq!(out.cell(GridPoint { col: 21, row: 4 }).unwrap().ch, '─');
    assert_eq!(out.cell(GridPoint { col: 19, row: 4 }).unwrap().ch, ' ');
}
