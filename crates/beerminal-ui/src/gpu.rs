//! GPU device and window surface.

use std::sync::Arc;

use beerminal_core::screen::Rgb;
use wgpu::{
    CompositeAlphaMode, CurrentSurfaceTexture, Device, DeviceDescriptor, Instance,
    InstanceDescriptor, PowerPreference, PresentMode, Queue, RequestAdapterOptions, Surface,
    SurfaceColorSpace, SurfaceConfiguration, SurfaceTexture, TextureFormat, TextureUsages,
};
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use crate::error::UiError;

pub(crate) const SURFACE_FORMAT: TextureFormat = TextureFormat::Bgra8UnormSrgb;

/// Outcome of asking the surface for the next frame.
pub(crate) enum Frame {
    Ready(SurfaceTexture),
    /// The surface was not ready or had to be rebuilt; try again on the next redraw.
    Retry,
}

/// Everything needed to draw into the window.
pub(crate) struct Gpu {
    instance: Instance,
    pub device: Device,
    pub queue: Queue,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    // Declared last so it is dropped after the surface that draws into it.
    window: Arc<Window>,
}

impl Gpu {
    pub(crate) fn new(window: Arc<Window>, event_loop: &ActiveEventLoop) -> Result<Self, UiError> {
        pollster::block_on(Self::create(window, event_loop))
    }

    async fn create(window: Arc<Window>, event_loop: &ActiveEventLoop) -> Result<Self, UiError> {
        let instance = Instance::new(InstanceDescriptor::new_with_display_handle(Box::new(
            event_loop.owned_display_handle(),
        )));
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(gpu_error)?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                // A terminal draws little; prefer the efficient GPU.
                power_preference: PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                ..RequestAdapterOptions::default()
            })
            .await
            .map_err(gpu_error)?;
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor::default())
            .await
            .map_err(gpu_error)?;

        let size = window.inner_size();
        let config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format: SURFACE_FORMAT,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: PresentMode::Fifo,
            alpha_mode: CompositeAlphaMode::Opaque,
            view_formats: Vec::new(),
            desired_maximum_frame_latency: 2,
            color_space: SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &config);

        Ok(Self {
            instance,
            device,
            queue,
            surface,
            config,
            window,
        })
    }

    pub(crate) fn window(&self) -> &Window {
        &self.window
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self.surface.configure(&self.device, &self.config);
    }

    pub(crate) fn next_frame(&mut self) -> Result<Frame, UiError> {
        match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) => Ok(Frame::Ready(frame)),
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => Ok(Frame::Retry),
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Suboptimal(_) => {
                self.surface.configure(&self.device, &self.config);
                Ok(Frame::Retry)
            }
            CurrentSurfaceTexture::Lost => {
                self.surface = self
                    .instance
                    .create_surface(Arc::clone(&self.window))
                    .map_err(gpu_error)?;
                self.surface.configure(&self.device, &self.config);
                Ok(Frame::Retry)
            }
            CurrentSurfaceTexture::Validation => {
                Err(UiError::Gpu("surface validation error".to_owned()))
            }
        }
    }
}

/// The clear color for an sRGB surface, which expects linear components.
pub(crate) fn clear_color(color: Rgb) -> wgpu::Color {
    wgpu::Color {
        r: srgb_to_linear(color.r),
        g: srgb_to_linear(color.g),
        b: srgb_to_linear(color.b),
        a: 1.0,
    }
}

fn srgb_to_linear(channel: u8) -> f64 {
    let value = f64::from(channel) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn gpu_error(error: impl std::fmt::Display) -> UiError {
    UiError::Gpu(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_conversion_keeps_extremes_and_darkens_midtones() {
        assert_eq!(srgb_to_linear(0), 0.0);
        assert!((srgb_to_linear(255) - 1.0).abs() < 1e-9);
        assert!((srgb_to_linear(128) - 0.2158).abs() < 1e-3);
    }
}
