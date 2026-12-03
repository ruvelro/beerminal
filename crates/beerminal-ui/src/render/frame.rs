//! Submission of one prepared frame to the window surface.

use beerminal_core::screen::Rgb;
use wgpu::{
    CommandEncoderDescriptor, LoadOp, Operations, RenderPassColorAttachment, RenderPassDescriptor,
    StoreOp, TextureViewDescriptor,
};

use super::renderer::TerminalRenderer;
use crate::error::UiError;
use crate::gpu::{clear_color, Frame, Gpu};

/// Whether the frame reached the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presented {
    Done,
    /// The surface was not ready; the caller should request another redraw.
    Retry,
    /// The window is hidden. Asking again at once would spin the CPU; the
    /// window is drawn again when it shows or something changes.
    Hidden,
}

/// Clears the window to `background` and draws what `renderer` has prepared.
pub(crate) fn present_frame(
    gpu: &mut Gpu,
    renderer: &mut TerminalRenderer,
    background: Rgb,
) -> Result<Presented, UiError> {
    let frame = match gpu.next_frame()? {
        Frame::Ready(frame) => frame,
        Frame::Retry => return Ok(Presented::Retry),
        Frame::Hidden => return Ok(Presented::Hidden),
    };
    let view = frame.texture.create_view(&TextureViewDescriptor::default());
    let mut encoder = gpu.device.create_command_encoder(&CommandEncoderDescriptor { label: None });
    {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(clear_color(background)),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        renderer.render(&mut pass)?;
    }
    gpu.queue.submit(Some(encoder.finish()));
    gpu.queue.present(frame);
    renderer.end_frame();
    Ok(Presented::Done)
}
