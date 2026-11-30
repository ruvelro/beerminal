//! A single character cell of the terminal grid.

use super::color::Color;

/// Text attributes of a cell, stored as a compact bit set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CellFlags(u16);

impl CellFlags {
    pub const NONE: Self = Self(0);
    pub const BOLD: Self = Self(1);
    pub const ITALIC: Self = Self(1 << 1);
    pub const UNDERLINE: Self = Self(1 << 2);
    pub const INVERSE: Self = Self(1 << 3);
    pub const DIM: Self = Self(1 << 4);
    pub const HIDDEN: Self = Self(1 << 5);
    pub const STRIKEOUT: Self = Self(1 << 6);
    /// The cell is the trailing half of a double-width character.
    pub const WIDE_SPACER: Self = Self(1 << 7);
    /// The cell is part of the user's text selection.
    pub const SELECTED: Self = Self(1 << 8);

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// Content and style of one grid position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub flags: CellFlags,
}

impl Cell {
    /// An empty cell with default colors.
    pub const BLANK: Self = Self {
        ch: ' ',
        fg: Color::Foreground,
        bg: Color::Background,
        flags: CellFlags::NONE,
    };

    /// Whether drawing this cell would put any glyph on screen.
    #[must_use]
    pub fn has_visible_glyph(&self) -> bool {
        self.ch != ' '
            && !self.flags.contains(CellFlags::HIDDEN)
            && !self.flags.contains(CellFlags::WIDE_SPACER)
    }
}

impl Default for Cell {
    fn default() -> Self {
        Self::BLANK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_combine_and_query() {
        let mut flags = CellFlags::BOLD;
        flags.insert(CellFlags::UNDERLINE);
        assert!(flags.contains(CellFlags::BOLD));
        assert!(flags.contains(CellFlags::UNDERLINE));
        assert!(!flags.contains(CellFlags::ITALIC));
    }

    #[test]
    fn blank_and_hidden_cells_have_no_glyph() {
        assert!(!Cell::BLANK.has_visible_glyph());
        let hidden = Cell {
            ch: 'x',
            flags: CellFlags::HIDDEN,
            ..Cell::BLANK
        };
        assert!(!hidden.has_visible_glyph());
        assert!(Cell {
            ch: 'x',
            ..Cell::BLANK
        }
        .has_visible_glyph());
    }
}
