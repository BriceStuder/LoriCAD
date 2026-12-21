//! The graphics the window was opened with, kept once at start for the
//! drawing views (`loricad_canvas::Gpu`): the GPU renderer draws through
//! them. One window system, one device, for the whole run.

use std::sync::OnceLock;

use eframe::egui_wgpu::RenderState;
use loricad_canvas::{Gpu, Health};

static GPU: OnceLock<Gpu> = OnceLock::new();

/// Keep the window's graphics, with the samples per pixel and the bits of
/// depth buffer it was opened with.
pub fn keep(render: Option<RenderState>, samples: u16, depth: u8) {
    if let Some(render) = render {
        let depth = eframe::egui_wgpu::depth_format_from_bits(depth, 0);
        let _ = GPU.set(Gpu::new(render, u32::from(samples), depth));
    }
}

/// The window's graphics, if the renderer gave any.
pub fn gpu() -> Option<Gpu> {
    GPU.get().cloned()
}

/// What has gone wrong with them (`graphics_failure.rs`), the device
/// looked at first so a loss is known before the frame is painted.
pub fn health() -> Option<&'static Health> {
    GPU.get().map(Gpu::check)
}
