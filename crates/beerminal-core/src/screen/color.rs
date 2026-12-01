//! Colors as a terminal program expresses them, before theme resolution.

/// A concrete 24-bit color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Builds a color from `0xRRGGBB`.
    #[must_use]
    pub const fn from_u32(value: u32) -> Self {
        Self::new((value >> 16) as u8, (value >> 8) as u8, value as u8)
    }

    /// Parses `#RRGGBB` (the leading `#` is optional).
    #[must_use]
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok().map(Self::from_u32)
    }

    /// This color moved `percent` of the way towards `other`.
    #[must_use]
    pub fn mixed(self, other: Self, percent: u8) -> Self {
        let percent = u16::from(percent.min(100));
        let mix = |from: u8, to: u8| {
            ((u16::from(from) * (100 - percent) + u16::from(to) * percent) / 100) as u8
        };
        Self::new(mix(self.r, other.r), mix(self.g, other.g), mix(self.b, other.b))
    }

    /// Returns this color scaled towards black, used for the "dim" attribute.
    #[must_use]
    pub fn dimmed(self) -> Self {
        let scale = |channel: u8| (u16::from(channel) * 2 / 3) as u8;
        Self::new(scale(self.r), scale(self.g), scale(self.b))
    }
}

/// A color requested by a program; indexed and default colors depend on the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Color {
    /// The theme's default text color.
    Foreground,
    /// The theme's default background color.
    Background,
    /// An entry of the 256-color table.
    Indexed(u8),
    /// An explicit true-color value.
    Rgb(Rgb),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_with_and_without_hash() {
        assert_eq!(Rgb::from_hex("#ff8000"), Some(Rgb::new(255, 128, 0)));
        assert_eq!(Rgb::from_hex("0A0b0C"), Some(Rgb::new(10, 11, 12)));
    }

    #[test]
    fn rejects_malformed_hex() {
        for bad in ["", "#fff", "#gggggg", "#ff80001", "+f8000", "ff 000"] {
            assert_eq!(Rgb::from_hex(bad), None, "{bad}");
        }
    }
}
