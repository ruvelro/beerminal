//! Finding the link under a grid position.

use std::ops::Range;

use super::url::SafeUrl;
use crate::screen::{CellFlags, GridPoint, ScreenSnapshot};

/// A link found in a row of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub url: SafeUrl,
    /// The columns of the row the link's text takes up.
    pub columns: Range<usize>,
}

/// Returns the URL that covers column `column` of a row of text, if any.
#[must_use]
pub fn url_at(row: &[char], column: usize) -> Option<SafeUrl> {
    link_at(row, column).map(|link| link.url)
}

/// Underlines the link under `point`, if there is one, to show it can be opened.
pub fn underline_link_at(snapshot: &mut ScreenSnapshot, point: GridPoint) {
    let row: Vec<char> = snapshot.row(point.row).iter().map(|cell| cell.ch).collect();
    let Some(link) = link_at(&row, usize::from(point.col)) else {
        return;
    };
    for col in link.columns.filter_map(|col| u16::try_from(col).ok()) {
        let at = GridPoint { col, row: point.row };
        if let Some(mut cell) = snapshot.cell(at) {
            cell.flags.insert(CellFlags::UNDERLINE);
            snapshot.set(at, cell);
        }
    }
}

/// Returns the link that covers column `column` of a row of text, if any.
#[must_use]
pub fn link_at(row: &[char], column: usize) -> Option<Link> {
    if column >= row.len() || is_delimiter(row[column]) {
        return None;
    }
    let start = row[..column].iter().rposition(|ch| is_delimiter(*ch)).map_or(0, |i| i + 1);
    let end =
        row[column..].iter().position(|ch| is_delimiter(*ch)).map_or(row.len(), |i| column + i);
    let token: String = row[start..end].iter().collect();

    let scheme_offset = SafeUrl::schemes().iter().filter_map(|scheme| token.find(scheme)).min()?;
    let clicked_offset: usize = row[start..column].iter().map(|ch| ch.len_utf8()).sum();
    let candidate = trim_trailing_punctuation(&token[scheme_offset..]);
    let covers_click = (scheme_offset..scheme_offset + candidate.len()).contains(&clicked_offset);
    let url = covers_click.then(|| SafeUrl::parse(candidate)).flatten()?;
    let first = start + token[..scheme_offset].chars().count();
    Some(Link { url, columns: first..first + candidate.chars().count() })
}

fn is_delimiter(ch: char) -> bool {
    ch.is_whitespace() || ch.is_control() || matches!(ch, '"' | '\'' | '<' | '>' | '`' | '|')
}

/// Drops sentence punctuation and unbalanced closing brackets after a URL.
fn trim_trailing_punctuation(mut url: &str) -> &str {
    loop {
        let Some(last) = url.chars().last() else {
            return url;
        };
        let unbalanced = |open: char, close: char| {
            last == close && url.matches(close).count() > url.matches(open).count()
        };
        let trailing = matches!(last, '.' | ',' | ';' | ':' | '!' | '?')
            || unbalanced('(', ')')
            || unbalanced('[', ']')
            || unbalanced('{', '}');
        if !trailing {
            return url;
        }
        url = &url[..url.len() - last.len_utf8()];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, column: usize) -> Option<String> {
        let row: Vec<char> = text.chars().collect();
        url_at(&row, column).map(|url| url.as_str().to_owned())
    }

    #[test]
    fn finds_the_url_under_the_pointer() {
        let text = "ver https://example.com/docs ahora";
        assert_eq!(at(text, 10).as_deref(), Some("https://example.com/docs"));
        assert_eq!(at(text, 4).as_deref(), Some("https://example.com/docs"));
        assert_eq!(at(text, 1), None);
        assert_eq!(at(text, 30), None);
        assert_eq!(at(text, 99), None);
    }

    #[test]
    fn trailing_punctuation_is_not_part_of_the_url() {
        assert_eq!(at("(https://a.io/x).", 5).as_deref(), Some("https://a.io/x"));
        assert_eq!(
            at("https://a.io/wiki/Rust_(lang)", 5).as_deref(),
            Some("https://a.io/wiki/Rust_(lang)")
        );
        assert_eq!(at("visita https://a.io, gracias", 9).as_deref(), Some("https://a.io"));
    }

    #[test]
    fn clicks_before_the_scheme_or_on_trimmed_text_miss() {
        assert_eq!(at("url=https://a.io", 1), None);
        assert_eq!(at("url=https://a.io", 6).as_deref(), Some("https://a.io"));
        assert_eq!(at("https://a.io...", 14), None);
    }

    #[test]
    fn multibyte_text_before_the_url_is_handled() {
        assert_eq!(at("año→https://a.io", 6).as_deref(), Some("https://a.io"));
    }

    #[test]
    fn the_link_reports_the_columns_it_covers() {
        let row: Vec<char> = "año→(https://a.io/x).".chars().collect();
        let link = link_at(&row, 8).unwrap();
        assert_eq!(link.columns, 5..19);
        assert_eq!(link.url.as_str(), "https://a.io/x");
    }

    #[test]
    fn only_the_link_under_the_pointer_is_underlined() {
        use crate::screen::{Cell, GridSize};
        let mut snapshot = ScreenSnapshot::new(GridSize::new(20, 2));
        for (col, ch) in "ve http://a.io ya".chars().enumerate() {
            snapshot.set(GridPoint { col: col as u16, row: 1 }, Cell { ch, ..Cell::BLANK });
        }
        let underlined = |snapshot: &ScreenSnapshot| -> Vec<usize> {
            let row = snapshot.row(1).iter().enumerate();
            row.filter(|(_, cell)| cell.flags.contains(CellFlags::UNDERLINE))
                .map(|(col, _)| col)
                .collect()
        };
        underline_link_at(&mut snapshot, GridPoint { col: 0, row: 1 });
        assert!(underlined(&snapshot).is_empty());
        underline_link_at(&mut snapshot, GridPoint { col: 5, row: 1 });
        assert_eq!(underlined(&snapshot), (3..14).collect::<Vec<_>>());
    }

    #[test]
    fn other_schemes_are_ignored() {
        assert_eq!(at("ssh://host/path", 3), None);
    }
}
