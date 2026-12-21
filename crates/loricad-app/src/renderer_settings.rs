//! The "Drawing renderer" group of Settings > Performance: the GPU every
//! frame, or tiles made on the CPU ("GPU drawing" in `docs/ARCHITECTURE.md`).
//! Automatic, the default, uses the GPU on graphics hardware.

use eframe::egui;
use loricad_canvas::Renderer;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use crate::performance_settings::hint;

/// Whether `renderer` draws with the GPU on this machine's graphics: then
/// the drawing cache and the zoom settings, which are the tiles', do nothing.
pub fn draws_on_gpu(renderer: Renderer) -> bool {
    renderer.uses_gpu(crate::graphics::gpu().as_ref())
}

pub fn group(ui: &mut egui::Ui, theme: &Theme, renderer: &mut Renderer) {
    widgets::group_box(ui, theme, &t!("Drawing renderer"), |ui| {
        hint(
            ui,
            theme,
            &t!("The GPU draws the drawing afresh every frame, so a zoom or a pan shows at once. The tiles work on any machine. Automatic uses the GPU on graphics hardware and the tiles otherwise."),
        );
        ui.add_space(4.0);
        ui.radio_value(renderer, Renderer::Automatic, t!("Automatic"));
        ui.radio_value(renderer, Renderer::Gpu, t!("GPU"));
        ui.radio_value(renderer, Renderer::Tiles, t!("Tiles (software)"));
        let graphics = match crate::graphics::gpu() {
            Some(g) if g.is_software() => {
                t!(
                    "Graphics: %{name}, imitated in software",
                    name = g.describe()
                )
            }
            Some(g) => t!("Graphics: %{name}", name = g.describe()),
            None => t!("Graphics: none the drawing can use; the tiles draw"),
        };
        hint(ui, theme, &graphics);
    });
}
