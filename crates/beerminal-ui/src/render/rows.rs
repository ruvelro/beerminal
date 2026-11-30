//! Cache of shaped text, one entry per screen row.

use std::hash::{DefaultHasher, Hash, Hasher};

use beerminal_core::screen::{Cell, Rgb, ScreenSnapshot};
use beerminal_core::theme::Palette;
use glyphon::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, Weight, Wrap};

use super::spans::{row_spans, Span};
use crate::layout::Layout;

/// Shaped text that starts at a given column.
struct Run {
    column: u16,
    buffer: Buffer,
}

/// A row's shaped runs plus a fingerprint of the cells they were built from.
#[derive(Default)]
struct Row {
    runs: Vec<Run>,
    fingerprint: Option<u64>,
}

/// A run ready to be drawn: where it goes and its shaped text.
pub(crate) struct PlacedRun<'a> {
    pub row: usize,
    pub column: u16,
    pub buffer: &'a Buffer,
}

/// Shaped text for every row, reshaped only when a row's cells change.
#[derive(Default)]
pub(crate) struct RowCache {
    rows: Vec<Row>,
    /// Scratch string reused while building rows.
    text: String,
}

impl RowCache {
    /// Forgets everything, forcing a full reshape on the next sync.
    pub(crate) fn clear(&mut self) {
        self.rows.clear();
    }

    /// Brings the cache up to date with `snapshot`.
    pub(crate) fn sync(
        &mut self,
        snapshot: &ScreenSnapshot,
        palette: &Palette,
        font_system: &mut FontSystem,
        family: &str,
        layout: &Layout,
    ) {
        self.rows
            .resize_with(usize::from(snapshot.size().rows), Row::default);
        for (index, row) in self.rows.iter_mut().enumerate() {
            let cells = snapshot.row(u16::try_from(index).unwrap_or(u16::MAX));
            let fingerprint = Some(fingerprint(cells));
            if row.fingerprint == fingerprint {
                continue;
            }
            let spans = row_spans(cells, palette, &mut self.text);
            shape_row(row, &spans, &self.text, font_system, family, layout);
            row.fingerprint = fingerprint;
        }
    }

    pub(crate) fn runs(&self) -> impl Iterator<Item = PlacedRun<'_>> {
        self.rows.iter().enumerate().flat_map(|(row, cached)| {
            cached.runs.iter().map(move |run| PlacedRun {
                row,
                column: run.column,
                buffer: &run.buffer,
            })
        })
    }
}

/// Rebuilds a row's runs, reusing its existing text buffers.
fn shape_row(
    row: &mut Row,
    spans: &[Span],
    text: &str,
    font_system: &mut FontSystem,
    family: &str,
    layout: &Layout,
) {
    row.runs.truncate(spans.len());
    while row.runs.len() < spans.len() {
        row.runs.push(Run {
            column: 0,
            buffer: new_buffer(font_system, layout),
        });
    }
    for (run, span) in row.runs.iter_mut().zip(spans) {
        let mut attrs = Attrs::new()
            .family(Family::Name(family))
            .color(glyph_color(span.style.color));
        if span.style.bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if span.style.italic {
            attrs = attrs.style(Style::Italic);
        }
        run.column = span.column;
        run.buffer
            .set_text(&text[span.range.clone()], &attrs, Shaping::Advanced, None);
        run.buffer.shape_until_scroll(font_system, false);
    }
}

fn new_buffer(font_system: &mut FontSystem, layout: &Layout) -> Buffer {
    let mut buffer = Buffer::new(
        font_system,
        Metrics::new(layout.font_px, layout.cell.height),
    );
    buffer.set_wrap(Wrap::None);
    buffer.set_size(None, Some(layout.cell.height));
    buffer
}

fn fingerprint(cells: &[Cell]) -> u64 {
    let mut hasher = DefaultHasher::new();
    cells.hash(&mut hasher);
    hasher.finish()
}

pub(crate) fn glyph_color(color: Rgb) -> Color {
    Color::rgb(color.r, color.g, color.b)
}
