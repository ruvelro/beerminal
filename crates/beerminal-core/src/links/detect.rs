//! Finding the link under a grid position.

use super::url::SafeUrl;

/// Returns the URL that covers column `column` of a row of text, if any.
#[must_use]
pub fn url_at(row: &[char], column: usize) -> Option<SafeUrl> {
    if column >= row.len() || is_delimiter(row[column]) {
        return None;
    }
    let start = row[..column]
        .iter()
        .rposition(|ch| is_delimiter(*ch))
        .map_or(0, |i| i + 1);
    let end = row[column..]
        .iter()
        .position(|ch| is_delimiter(*ch))
        .map_or(row.len(), |i| column + i);
    let token: String = row[start..end].iter().collect();

    let scheme_offset = SafeUrl::schemes()
        .iter()
        .filter_map(|scheme| token.find(scheme))
        .min()?;
    let clicked_offset: usize = row[start..column].iter().map(|ch| ch.len_utf8()).sum();
    let candidate = trim_trailing_punctuation(&token[scheme_offset..]);
    let covers_click = (scheme_offset..scheme_offset + candidate.len()).contains(&clicked_offset);
    covers_click.then(|| SafeUrl::parse(candidate)).flatten()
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
        assert_eq!(
            at("(https://a.io/x).", 5).as_deref(),
            Some("https://a.io/x")
        );
        assert_eq!(
            at("https://a.io/wiki/Rust_(lang)", 5).as_deref(),
            Some("https://a.io/wiki/Rust_(lang)")
        );
        assert_eq!(
            at("visita https://a.io, gracias", 9).as_deref(),
            Some("https://a.io")
        );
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
    fn other_schemes_are_ignored() {
        assert_eq!(at("ssh://host/path", 3), None);
    }
}
