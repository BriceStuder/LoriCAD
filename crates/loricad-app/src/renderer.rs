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
    /// Bits of depth buffer asked for (0: none), where the GPU drawing keeps
    /// the drawing order of fills (`loricad_canvas::Gpu`). See `depth_bits`.
    pub depth: u8,
}

/// The depth buffer the GPU drawing asks for when it can have one.
const DEPTH_BITS: u8 = 32;

/// The backends tried first. Not eframe's default (every native backend and
/// OpenGL at once): on a Windows laptop with an NVIDIA and an AMD GPU, Vulkan
/// and OpenGL asked for together crash in the drivers before the window opens
/// (seen 20-12-2026, `spikes/gpu_lines`). Direct3D 12 with OpenGL works there.
/// OpenGL is not among them: through wgpu it draws nothing at all with a
/// multisampled depth buffer (egui's depth texture and its colour target do
/// not make a complete framebuffer; a blank window, seen with Mesa's software
/// OpenGL and with NVIDIA's on Windows, 21-12-2026), so it is the next try,
/// without the depth buffer. Software rendering on Linux (Mesa without a
/// Vulkan driver) gets there.
fn first_backends() -> wgpu::Backends {
    if cfg!(target_os = "windows") {
        wgpu::Backends::DX12
    } else {
        wgpu::Backends::PRIMARY
    }
}

/// The tries, best first: the usual backends with smooth edges, then any
/// backend at all with plain ones, for a graphics setup that offers neither
/// (some virtual machines and remote desktops). Without a last, plainer try the
/// program would not open there at all.
pub fn attempts() -> [Attempt; 3] {
    [
        Attempt {
            backends: first_backends(),
            multisampling: 4,
            depth: DEPTH_BITS,
        },
        Attempt {
            backends: wgpu::Backends::GL,
            multisampling: 4,
            depth: 0,
        },
        Attempt {
            backends: wgpu::Backends::all(),
            multisampling: 0,
            depth: 0,
        },
    ]
}

/// The depth buffer `attempt` really asks for: none where OpenGL may be
/// chosen with multisampling, which `WGPU_BACKEND` can bring about.
pub fn depth_bits(attempt: Attempt) -> u8 {
    let backends = wgpu::Backends::from_env().unwrap_or(attempt.backends);
    let gl = backends.contains(wgpu::Backends::GL);
    match gl && attempt.multisampling > 1 {
        true => 0,
        false => attempt.depth,
    }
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
        let [first, gl, last] = attempts();
        assert_eq!(first.multisampling, 4);
        assert_eq!((gl.backends, gl.multisampling), (wgpu::Backends::GL, 4));
        assert_eq!(
            (last.backends, last.multisampling),
            (wgpu::Backends::all(), 0),
            "without a plain last choice the program would not open on a graphics setup that has no multisampled configuration"
        );
        if std::env::var_os("WGPU_BACKEND").is_none() {
            assert!(
                !first.backends.contains(wgpu::Backends::GL),
                "OpenGL draws nothing with a multisampled depth buffer"
            );
            assert_eq!(depth_bits(first), DEPTH_BITS);
            assert_eq!(depth_bits(gl), 0, "OpenGL is the fallback, without depth");
        }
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
