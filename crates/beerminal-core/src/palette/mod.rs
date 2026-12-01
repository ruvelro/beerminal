//! The command palette: a list of things to do, narrowed by typing.

/// One entry of the palette: what it says and what choosing it means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem<A> {
    pub label: String,
    pub action: A,
}

/// The palette's state: what was typed and which match is highlighted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette<A> {
    query: String,
    items: Vec<PaletteItem<A>>,
    /// Position of the highlighted entry among the matches.
    selected: usize,
}

/// How well a label answers a query; lower is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Prefix,
    WordStart,
    Inside,
    Scattered,
}

impl<A> Palette<A> {
    #[must_use]
    pub fn new(items: Vec<PaletteItem<A>>) -> Self {
        Self { query: String::new(), items, selected: 0 }
    }

    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn insert(&mut self, text: &str) {
        self.query.extend(text.chars().filter(|ch| !ch.is_control()));
        self.selected = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    /// Moves the highlight `steps` matches down (negative: up), stopping at the ends.
    pub fn move_selection(&mut self, steps: isize) {
        let last = self.matches().len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(steps).min(last);
    }

    /// The entries that answer the query, best first; ties keep their
    /// original order.
    #[must_use]
    pub fn matches(&self) -> Vec<&PaletteItem<A>> {
        let query = self.query.to_lowercase();
        let mut ranked: Vec<(Rank, &PaletteItem<A>)> = self
            .items
            .iter()
            .filter_map(|item| rank(&item.label.to_lowercase(), &query).map(|rank| (rank, item)))
            .collect();
        ranked.sort_by_key(|(rank, _)| *rank);
        ranked.into_iter().map(|(_, item)| item).collect()
    }

    /// Position of the highlighted entry within [`Palette::matches`].
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The action of the highlighted entry, if anything matches.
    #[must_use]
    pub fn chosen(&self) -> Option<&A> {
        self.matches().get(self.selected).map(|item| &item.action)
    }
}

fn rank(label: &str, query: &str) -> Option<Rank> {
    if label.starts_with(query) {
        return Some(Rank::Prefix);
    }
    if let Some(at) = label.find(query) {
        let word_start = label[..at].chars().next_back().is_some_and(|ch| !ch.is_alphanumeric());
        return Some(if word_start { Rank::WordStart } else { Rank::Inside });
    }
    let mut wanted = query.chars().filter(|ch| !ch.is_whitespace()).peekable();
    for ch in label.chars() {
        if wanted.peek() == Some(&ch) {
            wanted.next();
        }
    }
    wanted.peek().is_none().then_some(Rank::Scattered)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette() -> Palette<u8> {
        let labels = ["Nueva pestaña", "Tema: dracula", "SSH: ssh web1", "Snippet: desplegar"];
        let items = labels
            .iter()
            .zip(0..)
            .map(|(label, action)| PaletteItem { label: (*label).to_owned(), action })
            .collect();
        Palette::new(items)
    }

    fn labels(palette: &Palette<u8>) -> Vec<&str> {
        palette.matches().iter().map(|item| item.label.as_str()).collect()
    }

    #[test]
    fn everything_is_listed_until_something_is_typed() {
        let mut palette = palette();
        assert_eq!(palette.matches().len(), 4);
        assert_eq!(palette.chosen(), Some(&0));
        palette.insert("zzz");
        assert!(palette.matches().is_empty());
        assert_eq!(palette.chosen(), None);
        palette.backspace();
        palette.backspace();
        palette.backspace();
        assert_eq!(palette.matches().len(), 4);
    }

    #[test]
    fn better_matches_come_first() {
        let mut palette = palette();
        palette.insert("s");
        assert_eq!(
            labels(&palette),
            ["SSH: ssh web1", "Snippet: desplegar", "Nueva pestaña"],
            "prefixes first, then inside a word"
        );
        palette.insert("sh");
        assert_eq!(labels(&palette), ["SSH: ssh web1"]);
        let mut scattered = self::palette();
        scattered.insert("TMDR");
        assert_eq!(labels(&scattered), ["Tema: dracula"], "letters in order, any case");
        let mut word = self::palette();
        word.insert("dra");
        assert_eq!(labels(&word), ["Tema: dracula"]);
    }

    #[test]
    fn the_highlight_moves_within_the_matches() {
        let mut palette = palette();
        palette.move_selection(-1);
        assert_eq!(palette.chosen(), Some(&0));
        palette.move_selection(2);
        assert_eq!(palette.chosen(), Some(&2));
        palette.move_selection(10);
        assert_eq!(palette.chosen(), Some(&3));
        palette.insert("tema");
        assert_eq!(palette.chosen(), Some(&1), "typing goes back to the best match");
    }
}
