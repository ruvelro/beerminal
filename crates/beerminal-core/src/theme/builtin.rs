//! Themes shipped with the program.

use super::name::ThemeName;
use super::palette::Palette;
use super::theme::Theme;
use crate::screen::Rgb;

pub const DEFAULT_DARK_THEME: &str = "beerminal-dark";
pub const DEFAULT_LIGHT_THEME: &str = "beerminal-light";

/// Names accepted by [`builtin_theme`].
pub const BUILTIN_THEME_NAMES: [&str; 4] = [
    DEFAULT_DARK_THEME,
    DEFAULT_LIGHT_THEME,
    "dracula",
    "solarized-dark",
];

/// Colors of a built-in theme as `0xRRGGBB` values.
struct Colors {
    foreground: u32,
    background: u32,
    cursor: u32,
    selection: u32,
    ansi: [u32; 16],
}

const LIGHT: Colors = Colors {
    foreground: 0x2b2f36,
    background: 0xfbfbfa,
    cursor: 0xc47f00,
    selection: 0xd6e4f7,
    ansi: [
        0x2b2f36, 0xc4343e, 0x3d8a2a, 0xa06a00, 0x2a6fc9, 0x9a3fb5, 0x1f8a94, 0x8a909c, 0x5c6370,
        0xd9535d, 0x4f9e3b, 0xb88114, 0x3f84dc, 0xae58c8, 0x2f9da7, 0x1c1f24,
    ],
};

const DRACULA: Colors = Colors {
    foreground: 0xf8f8f2,
    background: 0x282a36,
    cursor: 0xf8f8f2,
    selection: 0x44475a,
    ansi: [
        0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2, 0x6272a4,
        0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
    ],
};

const SOLARIZED_DARK: Colors = Colors {
    foreground: 0x839496,
    background: 0x002b36,
    cursor: 0x93a1a1,
    selection: 0x073642,
    ansi: [
        0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5, 0x002b36,
        0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
    ],
};

/// Returns the built-in theme called `name`, if there is one.
#[must_use]
pub fn builtin_theme(name: &ThemeName) -> Option<Theme> {
    let palette = match name.as_str() {
        DEFAULT_DARK_THEME => Palette::default_dark(),
        DEFAULT_LIGHT_THEME => palette_of(&LIGHT),
        "dracula" => palette_of(&DRACULA),
        "solarized-dark" => palette_of(&SOLARIZED_DARK),
        _ => return None,
    };
    Some(Theme {
        name: name.clone(),
        palette,
    })
}

fn palette_of(colors: &Colors) -> Palette {
    Palette {
        foreground: Rgb::from_u32(colors.foreground),
        background: Rgb::from_u32(colors.background),
        cursor: Rgb::from_u32(colors.cursor),
        selection: Rgb::from_u32(colors.selection),
        ansi: colors.ansi.map(Rgb::from_u32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_name_resolves() {
        for name in BUILTIN_THEME_NAMES {
            let name = ThemeName::parse(name).unwrap();
            assert!(builtin_theme(&name).is_some(), "{name:?}");
        }
    }

    #[test]
    fn unknown_names_do_not_resolve() {
        assert!(builtin_theme(&ThemeName::parse("nope").unwrap()).is_none());
    }

    #[test]
    fn light_theme_is_actually_light() {
        let theme = builtin_theme(&ThemeName::parse(DEFAULT_LIGHT_THEME).unwrap()).unwrap();
        assert!(theme.palette.background.r > theme.palette.foreground.r);
    }
}
