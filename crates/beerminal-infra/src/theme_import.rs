//! Reading color schemes written for other terminals: Alacritty and iTerm2.

use std::collections::HashMap;

use beerminal_core::screen::Rgb;
use beerminal_core::theme::ThemeSpec;
use toml::{Table, Value};

const ANSI_NAMES: [&str; 8] =
    ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
/// How far the selection is from the background towards the text color
/// when the scheme does not give one.
const SELECTION_MIX_PERCENT: u8 = 25;

/// The theme in an Alacritty configuration (`[colors.primary]`, …), or
/// `None` if `table` is not one. Colors it lacks are left empty, so that
/// validation names them.
pub(crate) fn alacritty_spec(table: &Table) -> Option<ThemeSpec> {
    let colors = table.get("colors")?.as_table()?;
    let color = |section: &str, key: &str| {
        let value = colors.get(section).and_then(|section| section.get(key));
        value.and_then(Value::as_str).map(normalized).unwrap_or_default()
    };
    let mut ansi = Vec::with_capacity(16);
    for section in ["normal", "bright"] {
        ansi.extend(ANSI_NAMES.iter().map(|name| color(section, name)));
    }
    Some(with_fallbacks(ThemeSpec {
        foreground: color("primary", "foreground"),
        background: color("primary", "background"),
        cursor: color("cursor", "cursor"),
        selection: color("selection", "background"),
        ansi,
    }))
}

/// The theme in an iTerm2 `.itermcolors` file (an XML property list).
pub(crate) fn iterm_spec(text: &str) -> ThemeSpec {
    let colors = iterm_colors(text);
    let color = |name: &str| colors.get(name).cloned().unwrap_or_default();
    with_fallbacks(ThemeSpec {
        foreground: color("Foreground Color"),
        background: color("Background Color"),
        cursor: color("Cursor Color"),
        selection: color("Selection Color"),
        ansi: (0..16).map(|index| color(&format!("Ansi {index} Color"))).collect(),
    })
}

/// Every `<key>Name</key><dict>…components…</dict>` of the file, as `#RRGGBB`.
///
/// The format is regular enough to read without an XML parser: a key
/// followed by a dictionary names a color, and the keys inside it are its
/// components, from 0 to 1.
fn iterm_colors(text: &str) -> HashMap<String, String> {
    let mut components: Vec<(String, [Option<f32>; 3])> = Vec::new();
    for entry in text.split("<key>").skip(1) {
        let Some((key, rest)) = entry.split_once("</key>") else {
            continue;
        };
        let rest = rest.trim_start();
        if rest.starts_with("<dict>") {
            components.push((key.to_owned(), [None; 3]));
            continue;
        }
        let channel = match key {
            "Red Component" => 0,
            "Green Component" => 1,
            "Blue Component" => 2,
            _ => continue,
        };
        if let (Some((_, slots)), Some(value)) = (components.last_mut(), plist_number(rest)) {
            slots[channel] = Some(value);
        }
    }
    let hex = |slots: [Option<f32>; 3]| {
        let [red, green, blue] = slots.map(|slot| slot.map(channel_byte));
        Some(hex_color(Rgb::new(red?, green?, blue?)))
    };
    components.into_iter().filter_map(|(name, slots)| Some((name, hex(slots)?))).collect()
}

/// The number in a leading `<real>` or `<integer>` element.
fn plist_number(text: &str) -> Option<f32> {
    let body = text.strip_prefix("<real>").or_else(|| text.strip_prefix("<integer>"))?;
    let (number, _) = body.split_once('<')?;
    number.trim().parse().ok().filter(|value: &f32| value.is_finite())
}

fn channel_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Alacritty also accepts `0xRRGGBB`.
fn normalized(color: &str) -> String {
    match color.strip_prefix("0x") {
        Some(digits) => format!("#{digits}"),
        None => color.to_owned(),
    }
}

/// Fills in the cursor and selection colors, which other terminals may
/// leave to be derived from the text and background colors.
fn with_fallbacks(mut spec: ThemeSpec) -> ThemeSpec {
    let parsed = |text: &str| Rgb::from_hex(text);
    if parsed(&spec.cursor).is_none() {
        spec.cursor.clone_from(&spec.foreground);
    }
    if parsed(&spec.selection).is_none() {
        if let (Some(text), Some(background)) = (parsed(&spec.foreground), parsed(&spec.background))
        {
            spec.selection = hex_color(background.mixed(text, SELECTION_MIX_PERCENT));
        }
    }
    spec
}

fn hex_color(color: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALACRITTY: &str = "
[colors.primary]
background = '0x101010'
foreground = '#f0f0f0'
[colors.cursor]
text = 'CellBackground'
cursor = 'CellForeground'
[colors.normal]
black = '#000000'
red = '#010000'
green = '#020000'
yellow = '#030000'
blue = '#040000'
magenta = '#050000'
cyan = '#060000'
white = '#070000'
[colors.bright]
black = '#080000'
red = '#090000'
green = '#0a0000'
yellow = '#0b0000'
blue = '#0c0000'
magenta = '#0d0000'
cyan = '#0e0000'
white = '#0f0000'
";

    #[test]
    fn alacritty_colors_map_to_a_spec() {
        let table: Table = ALACRITTY.parse().unwrap();
        let spec = alacritty_spec(&table).unwrap();
        assert_eq!(spec.background, "#101010");
        assert_eq!(spec.ansi.len(), 16);
        assert_eq!(spec.ansi[9], "#090000");
        assert_eq!(spec.cursor, "#f0f0f0", "a symbolic cursor color becomes the text color");
        assert_eq!(spec.selection, "#484848", "derived from text and background");
    }

    #[test]
    fn other_toml_is_not_an_alacritty_theme() {
        let table: Table = "foreground = '#ffffff'".parse().unwrap();
        assert!(alacritty_spec(&table).is_none());
    }

    fn iterm_color(name: &str, red: &str, green: &str, blue: &str) -> String {
        format!(
            "<key>{name}</key>\n<dict>\n<key>Alpha Component</key><real>1</real>\n\
             <key>Blue Component</key>\n<real>{blue}</real>\n\
             <key>Color Space</key><string>sRGB</string>\n\
             <key>Green Component</key><real>{green}</real>\n\
             <key>Red Component</key><real>{red}</real>\n</dict>\n"
        )
    }

    #[test]
    fn iterm_components_become_hex_colors() {
        let mut text = String::from("<plist version=\"1.0\"><dict>\n");
        for index in 0..16 {
            text += &iterm_color(&format!("Ansi {index} Color"), "0", "0.5", "1");
        }
        text += &iterm_color("Background Color", "0", "0", "0");
        text += &iterm_color("Foreground Color", "1", "1", "1");
        text += &iterm_color("Selection Color", "0.2", "0.2", "0.2");
        text += "</dict></plist>";
        let spec = iterm_spec(&text);
        assert_eq!(spec.ansi, vec!["#0080ff".to_owned(); 16]);
        assert_eq!(spec.selection, "#333333");
        assert_eq!(spec.cursor, "#ffffff", "no cursor color: the text color is used");
    }

    #[test]
    fn a_broken_iterm_file_leaves_colors_empty() {
        let spec = iterm_spec("<dict><key>Background Color</key><dict><key>Red");
        assert!(spec.background.is_empty());
        assert_eq!(spec.ansi.len(), 16);
    }
}
