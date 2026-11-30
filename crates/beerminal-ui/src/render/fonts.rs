//! Font loading and cell measurement.

use glyphon::{fontdb, Attrs, Buffer, Family, FontSystem, Metrics, Shaping};

use beerminal_core::screen::CellPixels;

use crate::error::UiError;

/// Font files loaded at start-up. Loading a short fixed list instead of
/// scanning every installed font keeps start-up fast and memory low.
const FONT_FILES: [&str; 3] = [
    "/System/Library/Fonts/Menlo.ttc",
    "/System/Library/Fonts/Apple Symbols.ttf",
    "/System/Library/Fonts/Apple Color Emoji.ttc",
];

const LINE_HEIGHT_FACTOR: f32 = 1.2;

pub(crate) fn load_font_system(family: &str) -> FontSystem {
    let mut database = fontdb::Database::new();
    for path in FONT_FILES {
        // A missing optional font only reduces glyph coverage.
        let _ = database.load_font_file(path);
    }
    let has_family = database
        .faces()
        .any(|face| face.families.iter().any(|(name, _)| name == family));
    if !has_family {
        database.load_system_fonts();
    }
    FontSystem::new_with_locale_and_db("en-US".to_owned(), database)
}

/// Cell size and the font size that makes glyphs fit it exactly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FontFit {
    pub cell: CellPixels,
    /// Font size adjusted so that one glyph advance is exactly one cell wide.
    pub font_px: f32,
}

/// Measures `family` at `font_px` and snaps the cell to whole pixels, so
/// that cell backgrounds tile without gaps and text stays on the grid.
pub(crate) fn fit_font(
    font_system: &mut FontSystem,
    family: &str,
    font_px: f32,
) -> Result<FontFit, UiError> {
    let height = (font_px * LINE_HEIGHT_FACTOR).round().max(1.0);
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
    FontFit {
        cell: CellPixels { width, height },
        font_px: font_px * width / advance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_size_is_adjusted_to_a_whole_pixel_advance() {
        let fit = snap_to_pixels(8.43, 14.0, 17.0);
        assert_eq!(
            fit.cell,
            CellPixels {
                width: 8.0,
                height: 17.0
            }
        );
        // At the adjusted size the advance is exactly the cell width.
        let advance_per_px = 8.43 / 14.0;
        assert!((fit.font_px * advance_per_px - 8.0).abs() < 1e-4);
    }

    #[test]
    fn tiny_fonts_keep_a_one_pixel_cell() {
        assert_eq!(snap_to_pixels(0.2, 1.0, 1.0).cell.width, 1.0);
    }
}
