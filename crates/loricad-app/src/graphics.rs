//! The graphics the window was opened with, kept once at start for the
//! drawing views (`loricad_canvas::Gpu`): the GPU renderer draws through
//! them. One window system, one device, for the whole run.

use std::sync::OnceLock;

use eframe::egui_wgpu::RenderState;
use loricad_canvas::Gpu;

static GPU: OnceLock<Gpu> = OnceLock::new();

/// Keep the window's graphics, with the samples per pixel it was opened with.
pub fn keep(render: Option<RenderState>, samples: u16) {
    if let Some(render) = render {
        let _ = GPU.set(Gpu::new(render, u32::from(samples)));
    }
}

/// The window's graphics, if the renderer gave any.
pub fn gpu() -> Option<Gpu> {
    GPU.get().cloned()
}
