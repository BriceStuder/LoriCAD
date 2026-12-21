//! Drawing the model tab on the GPU, step 1 of "Plan: GPU drawing" in
//! `docs/parking_lot.md`: the lines are a scene of segments kept on the GPU
//! (`scene.rs`), drawn every frame at that frame's camera (`lines.rs`), so a
//! zoom or a pan shows the drawing on the next frame. What the GPU does not
//! draw yet is painted live (`view/gpu_paint.rs`). The tiles stay as the
//! backup, chosen by [`Renderer`].

mod binding;
mod builder;
mod built;
mod chunks;
mod dashes;
mod detail;
mod fills;
mod glyphs;
mod health;
mod lines;
mod marks;
mod pipelines;
pub(crate) mod scene;
mod site;

pub(crate) use built::{Built, Shown, Source};
pub use health::Health;
pub(crate) use lines::{Draw, Pipeline, Runs, ViewUniform};
pub(crate) use site::Site;

use egui_wgpu::wgpu;

/// What draws the drawing: the user's choice (Settings > Performance).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Renderer {
    /// Tiles made on the CPU and kept (`layer_cache`): works on any machine.
    Tiles,
    /// The GPU, every frame.
    Gpu,
    /// The GPU on real graphics hardware, the tiles on software graphics or
    /// when the window has no graphics the drawing can use.
    #[default]
    Automatic,
}

impl Renderer {
    /// Whether the GPU draws, on the graphics `gpu` gives (none: the tiles).
    pub fn uses_gpu(self, gpu: Option<&Gpu>) -> bool {
        match (self, gpu) {
            (_, None) | (Renderer::Tiles, _) => false,
            // After an error from the device the tiles draw, for good.
            (_, Some(g)) if g.health.failed() => false,
            (Renderer::Gpu, Some(_)) => true,
            (Renderer::Automatic, Some(g)) => !g.is_software(),
        }
    }
}

/// The graphics the window is drawn with, as the app got them from eframe.
#[derive(Clone)]
pub struct Gpu {
    pub(crate) render: egui_wgpu::RenderState,
    /// Samples per pixel of the window's render pass.
    pub(crate) samples: u32,
    /// The format of its depth buffer, if it has one: the drawing order of
    /// fills is kept there (`fills.rs`).
    pub(crate) depth: Option<wgpu::TextureFormat>,
    /// The device's errors and loss, watched from the start.
    health: std::sync::Arc<Health>,
}

impl Gpu {
    pub fn new(
        render: egui_wgpu::RenderState,
        samples: u32,
        depth: Option<wgpu::TextureFormat>,
    ) -> Self {
        let health = Health::watch(&render.device);
        Self {
            render,
            samples,
            depth,
            health,
        }
    }

    /// What has gone wrong with the device (see `health.rs`).
    pub fn health(&self) -> &Health {
        &self.health
    }

    /// Look at the device without waiting, then what has gone wrong with
    /// it: wgpu tells of a loss only when the device is polled, and egui
    /// polls it while painting, after the frame's logic, where painting on a
    /// lost device panics. Called at the start of a frame, it lets the app
    /// act on a loss before that.
    pub fn check(&self) -> &Health {
        let _ = self.render.device.poll(wgpu::PollType::Poll);
        &self.health
    }

    /// Whether the graphics are imitated on the CPU (Microsoft Basic Render
    /// Driver, llvmpipe), where the tiles are the faster.
    pub fn is_software(&self) -> bool {
        self.render.adapter.get_info().device_type == wgpu::DeviceType::Cpu
    }

    /// The adapter's name and backend, for the settings page.
    pub fn describe(&self) -> String {
        let info = self.render.adapter.get_info();
        format!("{} ({:?})", info.name, info.backend)
    }
}

#[cfg(test)]
mod dash_tests;
#[cfg(test)]
mod detail_tests;
#[cfg(test)]
mod fill_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_tests;
