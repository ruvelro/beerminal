//! Font loading and cell measurement.

use std::path::PathBuf;

use glyphon::{fontdb, Attrs, Buffer, Family, FontSystem, Metrics, Shaping};

use beerminal_core::screen::CellPixels;

use crate::error::UiError;

/// Font files loaded at start-up. Loading a short fixed list instead of
/// scanning every installed font keeps start-up fast and memory low. Only
/// their tables of contents are read; a font's data is read when one of its
/// glyphs is first drawn.
const FONT_FILES: [&str; 4] = [
    "/System/Library/Fonts/Menlo.ttc",
    "/System/Library/Fonts/Apple Symbols.ttf",
    "/System/Library/Fonts/Apple Color Emoji.ttc",
    // Chinese, Japanese and Korean, which none of the above can draw.
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
];

/// Where macOS keeps fonts, besides the user's own folder.
const FONT_FOLDERS: [&str; 3] =
    ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/Library/Fonts"];

pub(crate) fn load_font_system(family: &str) -> FontSystem {
    let mut database = fontdb::Database::new();
    for path in FONT_FILES {
        // A missing optional font only reduces glyph coverage.
        let _ = database.load_font_file(path);
    }
    if !has_family(&database, family) {
        for file in files_named_like(family) {
            let _ = database.load_font_file(file);
        }
    }
    // A family whose files are named some other way: look at them all.
    if !has_family(&database, family) {
        database.load_system_fonts();
    }
    FontSystem::new_with_locale_and_db("en-US".to_owned(), database)
}

fn has_family(database: &fontdb::Database, family: &str) -> bool {
    database.faces().any(|face| face.families.iter().any(|(name, _)| name == family))
}

/// The installed font files whose name starts like `family`: "JetBrains
/// Mono" is in `JetBrainsMono-Regular.ttf`. Reading the names of a few
/// folders is far cheaper than opening every font in them.
fn files_named_like(family: &str) -> Vec<PathBuf> {
    let wanted = letters_of(family);
    if wanted.is_empty() {
        return Vec::new();
    }
    let own = std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Fonts"));
    FONT_FOLDERS
        .iter()
        .map(PathBuf::from)
        .chain(own)
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|entries| entries.filter_map(Result::ok))
        .filter(|entry| letters_of(&entry.file_name().to_string_lossy()).starts_with(&wanted))
        .map(|entry| entry.path())
        .collect()
}

/// `name` in lower case and without spaces, hyphens or other marks.
fn letters_of(name: &str) -> String {
    name.chars().filter(|ch| ch.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Cell size and the font size that makes glyphs fit it exactly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FontFit {
    pub cell: CellPixels,
    /// Font size adjusted so that one glyph advance is exactly one cell wide.
    pub font_px: f32,
}

/// Measures `family` at `font_px`, with rows `line_height` times as tall as
/// the font, and snaps the cell to whole pixels, so
/// that cell backgrounds tile without gaps and text stays on the grid.
pub(crate) fn fit_font(
    font_system: &mut FontSystem,
    family: &str,
    font_px: f32,
    line_height: f32,
) -> Result<FontFit, UiError> {
    let height = (font_px * line_height).round().max(1.0);
    let mut buffer = Buffer::new(font_system, Metrics::new(font_px, height));
    let attrs = Attrs::new().family(Family::Name(family));
    buffer.set_text("M", &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);

    let advance = buffer
        .layout_runs()
        .next()
        .and_then(|run| run.glyphs.first().map(|glyph| glyph.w))
        .filter(|advance| advance.is_finite() && *advance > 0.0)
        .ok_or_else(|| UiError::Font(format!("cannot measure font \"{family}\"")))?;

    Ok(snap_to_pixels(advance, font_px, height))
}

fn snap_to_pixels(advance: f32, font_px: f32, height: f32) -> FontFit {
    let width = advance.round().max(1.0);
    FontFit { cell: CellPixels { width, height }, font_px: font_px * width / advance }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_size_is_adjusted_to_a_whole_pixel_advance() {
        let fit = snap_to_pixels(8.43, 14.0, 17.0);
        assert_eq!(fit.cell, CellPixels { width: 8.0, height: 17.0 });
        // At the adjusted size the advance is exactly the cell width.
        let advance_per_px = 8.43 / 14.0;
        assert!((fit.font_px * advance_per_px - 8.0).abs() < 1e-4);
    }

    #[test]
    fn tiny_fonts_keep_a_one_pixel_cell() {
        assert_eq!(snap_to_pixels(0.2, 1.0, 1.0).cell.width, 1.0);
    }

    #[test]
    fn file_names_are_compared_by_their_letters() {
        assert_eq!(letters_of("JetBrains Mono"), "jetbrainsmono");
        assert!(letters_of("JetBrainsMono-Regular.ttf").starts_with(&letters_of("JetBrains Mono")));
        assert!(files_named_like("").is_empty());
    }

    #[test]
    fn the_default_fonts_can_draw_chinese_japanese_and_korean() {
        let mut fonts = load_font_system("Menlo");
        let mut buffer = Buffer::new(&mut fonts, Metrics::new(14.0, 17.0));
        let attrs = Attrs::new().family(Family::Name("Menlo"));
        buffer.set_text("日本語 中文", &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut fonts, false);
        let glyphs: Vec<u16> = buffer
            .layout_runs()
            .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.glyph_id))
            .collect();
        assert!(!glyphs.is_empty() && glyphs.iter().all(|glyph| *glyph != 0), "{glyphs:?}");
    }
}
