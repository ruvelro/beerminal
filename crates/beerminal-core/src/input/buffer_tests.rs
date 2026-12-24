//! Tests of `buffer`.

use super::*;

fn buffer(text: &str, cursor: usize) -> LineBuffer {
    let mut buffer = LineBuffer::with_text(text);
    buffer.cursor = cursor;
    buffer
}

#[test]
fn typing_and_deleting_respect_multibyte_characters() {
    let mut line = LineBuffer::default();
    line.insert("año");
    assert_eq!((line.text(), line.cursor()), ("año", 4));
    assert!(line.delete_back());
    assert!(line.delete_back());
    assert_eq!((line.text(), line.cursor()), ("a", 1));
    assert!(line.move_left());
    assert!(line.delete_forward());
    assert!(line.is_empty());
    assert!(!line.delete_back());
    assert!(!line.delete_forward());
}

#[test]
fn what_looks_like_one_character_is_moved_over_and_deleted_whole() {
    // A decomposed accent, a family joined by invisible characters, a flag.
    for character in ["e\u{301}", "👨\u{200d}👩\u{200d}👧", "🇪🇸", "👍🏽"] {
        let mut line = LineBuffer::default();
        line.insert("a");
        line.insert(character);
        line.insert("b");
        assert!(line.move_left());
        assert!(line.move_left());
        assert_eq!(line.cursor(), 1, "{character}: one step back over it");
        assert!(line.move_right());
        assert_eq!(line.cursor(), 1 + character.len(), "{character}: one step forward");
        assert!(line.delete_back());
        assert_eq!(line.text(), "ab", "{character}: nothing of it is left behind");
        line.insert(character);
        assert!(line.move_left());
        assert!(line.delete_forward());
        assert_eq!(line.text(), "ab", "{character}");
    }
}

#[test]
fn control_characters_are_never_inserted() {
    let mut line = LineBuffer::default();
    line.insert("ls\x1b[31m\x07 -l\r\nfin\tx\0");
    assert_eq!(line.text(), "ls[31m -l\nfin\tx");
}

#[test]
fn replacing_a_span_moves_the_cursor_after_it() {
    let mut line = LineBuffer::with_text("git chec main");
    assert!(line.replace(4..8, "checkout"));
    assert_eq!((line.text(), line.cursor()), ("git checkout main", 12));
    assert!(!line.replace(40..50, "x"), "out of range");
    assert_eq!(line.text(), "git checkout main");
}

#[test]
fn word_and_line_kills() {
    let mut line = LineBuffer::with_text("git commit -m hola");
    assert!(line.delete_word_back());
    assert_eq!(line.text(), "git commit -m ");
    line.cursor = 4;
    assert!(line.kill_to_line_end());
    assert_eq!(line.text(), "git ");
    assert!(line.kill_to_line_start());
    assert!(line.is_empty());
}

#[test]
fn kills_stay_within_the_current_line() {
    let mut line = buffer("uno\ndos\ntres", 6);
    assert!(line.kill_to_line_start());
    assert_eq!(line.text(), "uno\ns\ntres");
    assert!(line.kill_to_line_end());
    assert_eq!(line.text(), "uno\n\ntres");
}

#[test]
fn horizontal_movement() {
    let mut line = LineBuffer::with_text("ls -la src");
    assert!(line.move_word_left());
    assert_eq!(line.cursor(), 7);
    assert!(line.move_line_start());
    assert!(!line.move_left());
    assert!(line.move_word_right());
    assert_eq!(line.cursor(), 2);
    assert!(line.move_line_end());
    assert!(line.cursor_at_end());
    assert!(!line.move_right());
}

#[test]
fn vertical_movement_keeps_the_column() {
    let mut line = buffer("largo\nño\nfinal", 4);
    assert!(line.move_down());
    assert_eq!(line.cursor(), 9, "clamped to the end of the shorter line");
    assert!(line.move_down());
    assert_eq!(&line.text()[line.cursor()..], "nal");
    assert!(!line.move_down());
    assert!(line.move_up());
    assert!(line.move_up());
    assert_eq!(line.cursor(), 2);
    assert!(!line.move_up());
}

#[test]
fn vertical_movement_never_lands_inside_a_character() {
    // A family emoji is seven code points and an accented letter two.
    let mut buffer = LineBuffer::default();
    buffer.insert("abc\n👨‍👩‍👧e\u{301}x");
    assert!(buffer.move_up());
    assert_eq!(buffer.cursor(), 3, "third column of a three-letter line");
    buffer.move_line_start();
    buffer.move_right();
    assert!(buffer.move_down());
    assert_eq!(&buffer.text()[buffer.cursor()..], "e\u{301}x", "right after the emoji");
}
