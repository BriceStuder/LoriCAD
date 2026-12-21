//! The "Drawing renderer" group of Settings > Performance: tiles made on the
//! CPU, or the GPU every frame ("Plan: GPU drawing" in `docs/parking_lot.md`:
//! lines, fills and text so far, the rest still painted the old way).

use eframe::egui;
use loricad_canvas::Renderer;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use crate::performance_settings::hint;

pub fn group(ui: &mut egui::Ui, theme: &Theme, renderer: &mut Renderer) {
    widgets::group_box(ui, theme, &t!("Drawing renderer"), |ui| {
        hint(
            ui,
            theme,
            &t!("The GPU draws the drawing afresh every frame, so a zoom or a pan shows at once; so far it draws lines, fills and text, and paints the rest as before. The tiles work on any machine. Automatic uses the GPU on graphics hardware and the tiles otherwise."),
        );
        ui.add_space(4.0);
        ui.radio_value(renderer, Renderer::Tiles, t!("Tiles (software)"));
        ui.radio_value(renderer, Renderer::Gpu, t!("GPU (experimental)"));
        ui.radio_value(renderer, Renderer::Automatic, t!("Automatic"));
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
