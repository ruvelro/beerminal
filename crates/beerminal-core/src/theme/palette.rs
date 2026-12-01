//! The color table of a theme.

use crate::screen::{Color, Rgb};

/// Base colors of a theme. The 240 extended colors are derived, as in xterm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    /// Background of selected text.
    pub selection: Rgb,
    pub ansi: [Rgb; 16],
}

impl Palette {
    /// The colors of the tab bar: a strip a little apart from the
    /// background, with subdued text for the tabs that are not shown.
    #[must_use]
    pub fn tab_bar_style(&self) -> crate::screen::TabBarStyle {
        crate::screen::TabBarStyle {
            bar: self.background.mixed(self.foreground, 10),
            muted: self.foreground.mixed(self.background, 45),
            accent: self.ansi[3],
        }
    }

    /// The built-in dark theme used until user themes are loaded.
    #[must_use]
    pub const fn default_dark() -> Self {
        Self {
            foreground: Rgb::new(0xd8, 0xdc, 0xe4),
            background: Rgb::new(0x16, 0x18, 0x1d),
            cursor: Rgb::new(0xf2, 0xb1, 0x34),
            selection: Rgb::new(0x33, 0x41, 0x5a),
            ansi: [
                Rgb::new(0x2a, 0x2e, 0x37),
                Rgb::new(0xe0, 0x6c, 0x75),
                Rgb::new(0x98, 0xc3, 0x79),
                Rgb::new(0xe5, 0xc0, 0x7b),
                Rgb::new(0x61, 0xaf, 0xef),
                Rgb::new(0xc6, 0x78, 0xdd),
                Rgb::new(0x56, 0xb6, 0xc2),
                Rgb::new(0xb8, 0xbe, 0xc9),
                Rgb::new(0x5c, 0x63, 0x70),
                Rgb::new(0xf0, 0x8a, 0x91),
                Rgb::new(0xb1, 0xd9, 0x94),
                Rgb::new(0xf0, 0xd3, 0x99),
                Rgb::new(0x82, 0xc2, 0xf5),
                Rgb::new(0xd7, 0x97, 0xea),
                Rgb::new(0x7c, 0xcd, 0xd7),
                Rgb::new(0xf2, 0xf4, 0xf8),
            ],
        }
    }

    /// Turns a program-requested color into a concrete one.
    #[must_use]
    pub fn resolve(&self, color: Color) -> Rgb {
        match color {
            Color::Foreground => self.foreground,
            Color::Background => self.background,
            Color::Rgb(rgb) => rgb,
            Color::Indexed(index) => self.indexed(index),
        }
    }

    fn indexed(&self, index: u8) -> Rgb {
        match index {
            0..=15 => self.ansi[usize::from(index)],
            16..=231 => color_cube(index - 16),
            232..=255 => grayscale(index - 232),
        }
    }
}

/// xterm's 6x6x6 color cube; `offset` is in `0..216`.
fn color_cube(offset: u8) -> Rgb {
    let level = |step: u8| if step == 0 { 0 } else { 55 + step * 40 };
    Rgb::new(level(offset / 36), level(offset / 6 % 6), level(offset % 6))
}

/// xterm's 24-step gray ramp; `step` is in `0..24`.
fn grayscale(step: u8) -> Rgb {
    let value = 8 + step * 10;
    Rgb::new(value, value, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_defaults_and_ansi() {
        let palette = Palette::default_dark();
        assert_eq!(palette.resolve(Color::Foreground), palette.foreground);
        assert_eq!(palette.resolve(Color::Background), palette.background);
        assert_eq!(palette.resolve(Color::Indexed(1)), palette.ansi[1]);
    }

    #[test]
    fn extended_colors_match_xterm() {
        let palette = Palette::default_dark();
        assert_eq!(palette.resolve(Color::Indexed(16)), Rgb::new(0, 0, 0));
        assert_eq!(palette.resolve(Color::Indexed(196)), Rgb::new(255, 0, 0));
        assert_eq!(palette.resolve(Color::Indexed(231)), Rgb::new(255, 255, 255));
        assert_eq!(palette.resolve(Color::Indexed(232)), Rgb::new(8, 8, 8));
        assert_eq!(palette.resolve(Color::Indexed(255)), Rgb::new(238, 238, 238));
    }

    #[test]
    fn explicit_rgb_passes_through() {
        let rgb = Rgb::new(1, 2, 3);
        assert_eq!(Palette::default_dark().resolve(Color::Rgb(rgb)), rgb);
    }
}
