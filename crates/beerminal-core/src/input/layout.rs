//! Places the edited text on the terminal grid.

use unicode_width::UnicodeWidthChar;

use crate::highlight::{Token, TokenKind};

const TAB_WIDTH: u16 = 4;

/// How a character of the edited line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Plain,
    Token(TokenKind),
    /// The dimmed history suggestion after the cursor.
    Ghost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyledChar {
    pub ch: char,
    pub style: TextStyle,
}

/// A character with its position relative to the row where editing started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedChar {
    pub row: u16,
    pub col: u16,
    pub ch: char,
    pub style: TextStyle,
    /// Number of cells it occupies (1 or 2).
    pub width: u16,
}

/// Where everything goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorLayout {
    pub chars: Vec<PlacedChar>,
    /// Cursor position as (row, column), relative like the characters.
    pub cursor: (u16, u16),
    /// Number of rows used.
    pub rows: u16,
}

/// Combines the text, its tokens and the suggestion into styled characters.
/// Returns them with the cursor's position counted in characters.
#[must_use]
pub fn styled_line(
    text: &str,
    cursor: usize,
    tokens: &[Token],
    suggestion: Option<&str>,
) -> (Vec<StyledChar>, usize) {
    let mut tokens = tokens.iter().peekable();
    let mut styled = Vec::with_capacity(text.len());
    for (offset, ch) in text.char_indices() {
        while tokens.next_if(|token| token.range.end <= offset).is_some() {}
        let style = tokens
            .peek()
            .filter(|token| token.range.contains(&offset))
            .map_or(TextStyle::Plain, |token| TextStyle::Token(token.kind));
        styled.push(StyledChar { ch, style });
    }
    let cursor_chars = text[..cursor.min(text.len())].chars().count();
    let ghost = suggestion.unwrap_or_default().chars();
    styled.extend(ghost.map(|ch| StyledChar {
        ch,
        style: TextStyle::Ghost,
    }));
    (styled, cursor_chars)
}

/// Lays out `chars` starting at column `origin_col` of a grid `cols` wide,
/// wrapping at the right edge. `cursor` is an index into `chars`.
#[must_use]
pub fn layout_line(
    chars: &[StyledChar],
    cursor: usize,
    origin_col: u16,
    cols: u16,
) -> EditorLayout {
    let cols = cols.max(2);
    let (mut row, mut col) = (0u16, origin_col.min(cols - 1));
    let mut placed = Vec::with_capacity(chars.len());
    let mut cursor_position = None;

    for (index, styled) in chars.iter().enumerate() {
        let width = cell_width(styled.ch);
        // A character that does not fit moves to the next row, and so does the cursor before it.
        if styled.ch != '\n' && col + width > cols {
            row = row.saturating_add(1);
            col = 0;
        }
        if index == cursor {
            cursor_position = Some((row, col));
        }
        if styled.ch == '\n' {
            row = row.saturating_add(1);
            col = 0;
            continue;
        }
        let ch = if styled.ch == '\t' { ' ' } else { styled.ch };
        if width > 0 {
            placed.push(PlacedChar {
                row,
                col,
                ch,
                style: styled.style,
                width: width.min(2),
            });
        }
        col += width;
    }
    if col >= cols {
        row = row.saturating_add(1);
        col = 0;
    }
    EditorLayout {
        chars: placed,
        cursor: cursor_position.unwrap_or((row, col)),
        rows: row.saturating_add(1),
    }
}

fn cell_width(ch: char) -> u16 {
    match ch {
        '\t' => TAB_WIDTH,
        '\n' => 0,
        other => u16::try_from(other.width().unwrap_or(0)).unwrap_or(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Vec<StyledChar> {
        text.chars()
            .map(|ch| StyledChar {
                ch,
                style: TextStyle::Plain,
            })
            .collect()
    }

    #[test]
    fn text_starts_after_the_prompt_and_wraps() {
        let layout = layout_line(&plain("abcdefg"), 7, 6, 10);
        let positions: Vec<(u16, u16)> = layout.chars.iter().map(|c| (c.row, c.col)).collect();
        assert_eq!(
            positions,
            [(0, 6), (0, 7), (0, 8), (0, 9), (1, 0), (1, 1), (1, 2)]
        );
        assert_eq!(layout.cursor, (1, 3));
        assert_eq!(layout.rows, 2);
    }

    #[test]
    fn cursor_at_the_right_edge_moves_to_the_next_row() {
        let layout = layout_line(&plain("abcd"), 4, 6, 10);
        assert_eq!(layout.cursor, (1, 0));
        assert_eq!(layout.rows, 2);
        assert_eq!(layout_line(&plain("abc"), 1, 6, 10).cursor, (0, 7));
    }

    #[test]
    fn line_breaks_start_at_the_left_margin() {
        let layout = layout_line(&plain("ab\ncd"), 3, 4, 20);
        let positions: Vec<(u16, u16)> = layout.chars.iter().map(|c| (c.row, c.col)).collect();
        assert_eq!(positions, [(0, 4), (0, 5), (1, 0), (1, 1)]);
        assert_eq!(layout.cursor, (1, 0));
        assert_eq!(layout_line(&plain("ab\ncd"), 2, 4, 20).cursor, (0, 6));
    }

    #[test]
    fn wide_characters_take_two_cells_and_never_straddle_the_edge() {
        let layout = layout_line(&plain("a日b"), 3, 7, 10);
        let cells: Vec<(u16, u16, u16)> = layout
            .chars
            .iter()
            .map(|c| (c.row, c.col, c.width))
            .collect();
        assert_eq!(cells, [(0, 7, 1), (0, 8, 2), (1, 0, 1)]);
        let wrapped = layout_line(&plain("ab日"), 3, 7, 10);
        assert_eq!((wrapped.chars[2].row, wrapped.chars[2].col), (1, 0));
    }

    #[test]
    fn empty_line_has_the_cursor_at_the_origin() {
        let layout = layout_line(&[], 0, 5, 80);
        assert_eq!((layout.cursor, layout.rows), ((0, 5), 1));
    }

    #[test]
    fn styled_line_applies_tokens_and_appends_the_suggestion() {
        let tokens = [
            Token {
                range: 0..2,
                kind: TokenKind::Command,
            },
            Token {
                range: 3..6,
                kind: TokenKind::Option,
            },
        ];
        let (chars, cursor) = styled_line("ls -añ", 7, &tokens, Some("o"));
        let styles: Vec<TextStyle> = chars.iter().map(|c| c.style).collect();
        assert_eq!(styles[0], TextStyle::Token(TokenKind::Command));
        assert_eq!(styles[2], TextStyle::Plain);
        assert_eq!(styles[5], TextStyle::Token(TokenKind::Option));
        assert_eq!(styles[6], TextStyle::Ghost);
        assert_eq!(cursor, 6, "the cursor is counted in characters, not bytes");
    }
}
