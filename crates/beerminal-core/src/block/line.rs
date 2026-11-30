//! Line numbering that survives scrolling.

/// A line of the session's output, counted from the start of the session.
///
/// Unlike a screen row, it keeps identifying the same line as output scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct StreamLine(pub i64);

impl StreamLine {
    #[must_use]
    pub fn offset(self, lines: i64) -> Self {
        Self(self.0.saturating_add(lines))
    }
}
