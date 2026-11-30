//! The text being edited and its cursor.

use super::words::{word_end_after, word_start_before};

/// A (possibly multi-line) command line with a cursor.
///
/// The cursor is a byte offset that always lies on a character boundary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineBuffer {
    text: String,
    cursor: usize,
}

impl LineBuffer {
    /// A buffer holding `text` with the cursor at its end.
    #[must_use]
    pub fn with_text(text: &str) -> Self {
        let text = sanitize(text);
        Self {
            cursor: text.len(),
            text,
        }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    #[must_use]
    pub fn cursor_at_end(&self) -> bool {
        self.cursor == self.text.len()
    }

    /// Inserts `text` at the cursor. Control characters other than line
    /// breaks and tabs are dropped, so escape sequences can never be typed
    /// or pasted into a command unnoticed.
    pub fn insert(&mut self, text: &str) {
        let clean = sanitize(text);
        self.text.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
    }

    /// Replaces the bytes in `range` with `text`, leaving the cursor after it.
    /// Returns `false`, changing nothing, if `range` is not a valid span.
    pub fn replace(&mut self, range: std::ops::Range<usize>, text: &str) -> bool {
        if self.text.get(range.clone()).is_none() {
            return false;
        }
        let clean = sanitize(text);
        self.text.replace_range(range.clone(), &clean);
        self.cursor = range.start + clean.len();
        true
    }

    pub fn delete_back(&mut self) -> bool {
        let start = self.previous_boundary();
        self.remove(start, self.cursor)
    }

    pub fn delete_forward(&mut self) -> bool {
        let end = self.next_boundary();
        self.remove(self.cursor, end)
    }

    pub fn delete_word_back(&mut self) -> bool {
        let start = word_start_before(&self.text, self.cursor);
        self.remove(start, self.cursor)
    }

    /// Deletes from the start of the current line to the cursor.
    pub fn kill_to_line_start(&mut self) -> bool {
        let start = self.line_start();
        self.remove(start, self.cursor)
    }

    /// Deletes from the cursor to the end of the current line.
    pub fn kill_to_line_end(&mut self) -> bool {
        let end = self.line_end();
        self.remove(self.cursor, end)
    }

    pub fn move_left(&mut self) -> bool {
        self.move_to(self.previous_boundary())
    }

    pub fn move_right(&mut self) -> bool {
        self.move_to(self.next_boundary())
    }

    pub fn move_word_left(&mut self) -> bool {
        self.move_to(word_start_before(&self.text, self.cursor))
    }

    pub fn move_word_right(&mut self) -> bool {
        self.move_to(word_end_after(&self.text, self.cursor))
    }

    pub fn move_line_start(&mut self) -> bool {
        self.move_to(self.line_start())
    }

    pub fn move_line_end(&mut self) -> bool {
        self.move_to(self.line_end())
    }

    /// Moves to the same column of the previous line. Returns `false` on the first line.
    pub fn move_up(&mut self) -> bool {
        let start = self.line_start();
        if start == 0 {
            return false;
        }
        let column = self.text[start..self.cursor].chars().count();
        let previous_start = self.text[..start - 1]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        self.cursor = offset_of_column(&self.text, previous_start, start - 1, column);
        true
    }

    /// Moves to the same column of the next line. Returns `false` on the last line.
    pub fn move_down(&mut self) -> bool {
        let end = self.line_end();
        if end == self.text.len() {
            return false;
        }
        let column = self.text[self.line_start()..self.cursor].chars().count();
        let next_start = end + 1;
        let next_end = self.text[next_start..]
            .find('\n')
            .map_or(self.text.len(), |i| next_start + i);
        self.cursor = offset_of_column(&self.text, next_start, next_end, column);
        true
    }

    fn remove(&mut self, start: usize, end: usize) -> bool {
        if start == end {
            return false;
        }
        self.text.replace_range(start..end, "");
        self.cursor = start;
        true
    }

    fn move_to(&mut self, offset: usize) -> bool {
        let moved = offset != self.cursor;
        self.cursor = offset;
        moved
    }

    fn previous_boundary(&self) -> usize {
        self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn next_boundary(&self) -> usize {
        self.text[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |ch| self.cursor + ch.len_utf8())
    }

    fn line_start(&self) -> usize {
        self.text[..self.cursor]
            .rfind('\n')
            .map_or(0, |index| index + 1)
    }

    fn line_end(&self) -> usize {
        self.text[self.cursor..]
            .find('\n')
            .map_or(self.text.len(), |index| self.cursor + index)
    }
}

fn sanitize(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|ch| if ch == '\r' { '\n' } else { ch })
        .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t'))
        .collect()
}

/// Byte offset of the `column`-th character of the line `start..end`, or its end.
fn offset_of_column(text: &str, start: usize, end: usize, column: usize) -> usize {
    text[start..end]
        .char_indices()
        .nth(column)
        .map_or(end, |(index, _)| start + index)
}

#[cfg(test)]
mod tests {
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
}
