//! Turns a screen snapshot into GPU draw calls.
//!
//! Text is drawn with glyphon from a per-row cache of shaped runs. Solid
//! rectangles are drawn through glyphon's custom glyphs with a fully opaque
//! mask, which avoids a second render pipeline.

use beerminal_core::screen::ScreenSnapshot;
use beerminal_core::theme::Palette;
use glyphon::{
    Buffer, Cache, ContentType, CustomGlyph, FontSystem, Metrics, RasterizeCustomGlyphRequest,
    RasterizedCustomGlyph, Resolution, SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer,
    Viewport,
};
use wgpu::{MultisampleState, RenderPass};

use super::fonts::{fit_font, load_font_system};
use super::rects::{collect_rects, Rect};
use super::rows::{glyph_color, RowCache};
use crate::error::UiError;
use crate::gpu::{Gpu, SURFACE_FORMAT};
use crate::layout::Layout;

pub(crate) struct TerminalRenderer {
    font_system: FontSystem,
    font_family: String,
    swash_cache: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    text_renderer: TextRenderer,
    layout: Layout,
    rows: RowCache,
    /// Empty buffer that anchors the text area carrying the rectangles.
    rect_anchor: Buffer,
    rects: Vec<Rect>,
    rect_glyphs: Vec<CustomGlyph>,
}

impl TerminalRenderer {
    /// `font_px` and `padding` are in physical pixels.
    pub(crate) fn new(
        gpu: &Gpu,
        font_family: &str,
        font_px: f32,
        line_height: f32,
        padding: f32,
    ) -> Result<Self, UiError> {
        let mut font_system = load_font_system(font_family);
        let fit = fit_font(&mut font_system, font_family, font_px, line_height)?;
        let layout = Layout {
            cell: fit.cell,
            font_px: fit.font_px,
            padding,
            header_extra: 0.0,
            footer: false,
        };

        let cache = Cache::new(&gpu.device);
        let viewport = Viewport::new(&gpu.device, &cache);
        let mut atlas = TextAtlas::new(&gpu.device, &gpu.queue, &cache, SURFACE_FORMAT);
        let text_renderer =
            TextRenderer::new(&mut atlas, &gpu.device, MultisampleState::default(), None);
        let rect_anchor = anchor_buffer(&mut font_system, &layout);

        Ok(Self {
            font_system,
            font_family: font_family.to_owned(),
            swash_cache: SwashCache::new(),
            viewport,
            atlas,
            text_renderer,
            layout,
            rows: RowCache::default(),
            rect_anchor,
            rects: Vec::new(),
            rect_glyphs: Vec::new(),
        })
    }

    /// Applies a new font or padding, discarding everything shaped so far.
    pub(crate) fn reconfigure(
        &mut self,
        font_family: &str,
        font_px: f32,
        line_height: f32,
        padding: f32,
    ) -> Result<(), UiError> {
        if font_family != self.font_family {
            self.font_system = load_font_system(font_family);
            self.font_family = font_family.to_owned();
        }
        let fit = fit_font(&mut self.font_system, font_family, font_px, line_height)?;
        let Layout { header_extra, footer, .. } = self.layout;
        self.layout =
            Layout { cell: fit.cell, font_px: fit.font_px, padding, header_extra, footer };
        self.rect_anchor = anchor_buffer(&mut self.font_system, &self.layout);
        self.invalidate();
        Ok(())
    }

    /// Forces every row to be reshaped on the next frame (e.g. after a theme change).
    pub(crate) fn invalidate(&mut self) {
        self.rows.clear();
    }

    /// Sets how much taller than a normal row the first one is drawn (the
    /// tab bar), in pixels; 0 for a plain first row.
    pub(crate) fn set_header_extra(&mut self, extra: f32) {
        self.layout.header_extra = extra;
    }

    /// Sets whether the last row is the status bar.
    pub(crate) fn set_footer(&mut self, footer: bool) {
        self.layout.footer = footer;
    }

    pub(crate) fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Uploads everything needed to draw `snapshot`.
    pub(crate) fn prepare(
        &mut self,
        gpu: &Gpu,
        snapshot: &ScreenSnapshot,
        palette: &Palette,
    ) -> Result<(), UiError> {
        let (width, height) = gpu.size();
        self.viewport.update(&gpu.queue, Resolution { width, height });
        self.rows.sync(snapshot, palette, &mut self.font_system, &self.font_family, &self.layout);
        self.sync_rects(snapshot, palette);

        let bounds = TextBounds {
            left: 0,
            top: 0,
            right: i32::try_from(width).unwrap_or(i32::MAX),
            bottom: i32::try_from(height).unwrap_or(i32::MAX),
        };
        let default_color = glyph_color(palette.foreground);
        let origin = self.layout.padding;
        let cell = self.layout.cell;
        let layout = self.layout;

        let rect_area = TextArea {
            buffer: &self.rect_anchor,
            left: origin,
            top: origin,
            scale: 1.0,
            bounds,
            default_color,
            custom_glyphs: &self.rect_glyphs,
        };
        let text_areas = self.rows.runs().map(|run| TextArea {
            buffer: run.buffer,
            left: origin + f32::from(run.column) * cell.width,
            top: origin + layout.text_top(run.row as f32),
            scale: 1.0,
            bounds,
            default_color,
            custom_glyphs: &[],
        });

        self.text_renderer
            .prepare_with_custom(
                &gpu.device,
                &gpu.queue,
                &mut self.font_system,
                &mut self.atlas,
                &self.viewport,
                std::iter::once(rect_area).chain(text_areas),
                &mut self.swash_cache,
                rasterize_solid,
            )
            .map_err(|error| UiError::Gpu(error.to_string()))
    }

    pub(crate) fn render(&self, pass: &mut RenderPass<'_>) -> Result<(), UiError> {
        self.text_renderer
            .render(&self.atlas, &self.viewport, pass)
            .map_err(|error| UiError::Gpu(error.to_string()))
    }

    /// Frees atlas space of glyphs that were not used in the last frame.
    pub(crate) fn end_frame(&mut self) {
        self.atlas.trim();
    }

    fn sync_rects(&mut self, snapshot: &ScreenSnapshot, palette: &Palette) {
        collect_rects(snapshot, palette, &self.layout, &mut self.rects);
        self.rect_glyphs.clear();
        self.rect_glyphs.extend(self.rects.iter().map(|rect| CustomGlyph {
            id: 0,
            left: rect.x,
            top: rect.y,
            width: rect.width,
            height: rect.height,
            color: Some(glyph_color(rect.color)),
            snap_to_physical_pixel: true,
            metadata: 0,
        }));
    }
}

fn anchor_buffer(font_system: &mut FontSystem, layout: &Layout) -> Buffer {
    Buffer::new(font_system, Metrics::new(layout.font_px, layout.cell.height))
}

/// Every custom glyph is a solid rectangle: a fully opaque coverage mask.
fn rasterize_solid(request: RasterizeCustomGlyphRequest) -> Option<RasterizedCustomGlyph> {
    let pixels = usize::from(request.width) * usize::from(request.height);
    Some(RasterizedCustomGlyph { data: vec![u8::MAX; pixels], content_type: ContentType::Mask })
}
