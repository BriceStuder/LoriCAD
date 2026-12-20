//! How the window is drawn: eframe's wgpu renderer (Direct3D 12 on Windows,
//! Vulkan on Linux, OpenGL as the fallback on both). It replaced the OpenGL
//! renderer (glow) so the canvas can draw its own geometry on the GPU in safe
//! Rust: custom drawing through glow needs `unsafe` on every call.

use eframe::egui_wgpu::{self, wgpu};

/// What the window asks of the graphics system on one try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub backends: wgpu::Backends,
    /// Samples per pixel. Filled glyph meshes have no feathered edge of their
    /// own, so 4 smooths them; 0 draws the same picture with harder edges.
    pub multisampling: u16,
}

/// The backends tried first. Not eframe's default (every native backend and
/// OpenGL at once): on a Windows laptop with an NVIDIA and an AMD GPU, Vulkan
/// and OpenGL asked for together crash in the drivers before the window opens
/// (seen 20-12-2026, `spikes/gpu_lines`). Direct3D 12 with OpenGL works there.
/// Linux keeps Vulkan with OpenGL, which software rendering (Mesa without a
/// Vulkan driver) needs.
fn first_backends() -> wgpu::Backends {
    if cfg!(target_os = "windows") {
        wgpu::Backends::DX12 | wgpu::Backends::GL
    } else {
        wgpu::Backends::PRIMARY | wgpu::Backends::GL
    }
}

/// The tries, best first: the usual backends with smooth edges, then any
/// backend at all with plain ones, for a graphics setup that offers neither
/// (some virtual machines and remote desktops). Without a last, plainer try the
/// program would not open there at all.
pub fn attempts() -> [Attempt; 2] {
    [
        Attempt {
            backends: first_backends(),
            multisampling: 4,
        },
        Attempt {
            backends: wgpu::Backends::all(),
            multisampling: 0,
        },
    ]
}

/// The renderer's settings for `attempt`. `WGPU_BACKEND` (for example `gl` or
/// `vulkan`) still overrides the backends, for a user whose graphics setup
/// needs another.
pub fn wgpu_options(attempt: Attempt) -> egui_wgpu::WgpuConfiguration {
    let mut config = egui_wgpu::WgpuConfiguration::default();
    if let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut config.wgpu_setup {
        setup.instance_descriptor.backends = wgpu::Backends::from_env().unwrap_or(attempt.backends);
    }
    config
}

/// Whether `error` is the graphics system refusing what was asked (no
/// adapter, no device, no surface), which a plainer try may still get.
pub fn is_refused(error: &eframe::Error) -> bool {
    matches!(error, eframe::Error::Wgpu(..))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_asks_for_smooth_edges_first_and_can_settle_for_any_backend_and_none() {
        let [first, last] = attempts();
        assert_eq!(first.multisampling, 4);
        assert_eq!(
            (last.backends, last.multisampling),
            (wgpu::Backends::all(), 0),
            "without a plain last choice the program would not open on a graphics setup that has no multisampled configuration"
        );
        assert!(
            first.backends.contains(wgpu::Backends::GL),
            "OpenGL is the fallback"
        );
        if cfg!(target_os = "windows") {
            assert!(
                !first.backends.contains(wgpu::Backends::VULKAN),
                "Vulkan with OpenGL crashes on some laptops with two GPUs"
            );
        }
    }

    #[test]
    fn the_backends_asked_for_reach_the_renderer() {
        let attempt = attempts()[0];
        let config = wgpu_options(attempt);
        let egui_wgpu::WgpuSetup::CreateNew(setup) = &config.wgpu_setup else {
            panic!("a new instance is made");
        };
        if std::env::var_os("WGPU_BACKEND").is_none() {
            assert_eq!(setup.instance_descriptor.backends, attempt.backends);
        }
    }
}
