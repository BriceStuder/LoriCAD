//! The insertion options under the thumbnails: scale X and Y (Y follows X
//! while Uniform is ticked), the angle or Rotate on screen, Repeat
//! placement, and Library layer with the layer the blocks shown go on.

use eframe::egui;
use rust_i18n::t;

use super::place::{usable_factor, InsertOptions};

/// A scale field that keeps its last usable value: zero is refused.
fn factor(ui: &mut egui::Ui, value: &mut f64, enabled: bool) {
    let before = *value;
    ui.add_enabled(
        enabled,
        egui::DragValue::new(value)
            .speed(0.01)
            .max_decimals(4)
            .update_while_editing(false),
    );
    if !usable_factor(*value) {
        *value = before;
    }
}

/// `goes_to` is the layer every block shown goes on, when it is one.
pub fn show(ui: &mut egui::Ui, options: &mut InsertOptions, goes_to: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(t!("Scale X"));
        factor(ui, &mut options.scale_x, true);
        ui.label("Y");
        if options.uniform {
            options.scale_y = options.scale_x;
        }
        factor(ui, &mut options.scale_y, !options.uniform);
        ui.checkbox(&mut options.uniform, t!("Uniform"));
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut options.rotate_on_screen, t!("Rotate on screen"));
        ui.add_space(6.0);
        ui.add_enabled_ui(!options.rotate_on_screen, |ui| {
            ui.label(t!("Angle"));
            ui.add(
                egui::DragValue::new(&mut options.angle)
                    .speed(1.0)
                    .max_decimals(4)
                    .suffix("°")
                    .update_while_editing(false),
            );
        });
    });
    ui.checkbox(&mut options.repeat, t!("Repeat placement"));
    ui.horizontal(|ui| {
        ui.checkbox(&mut options.library_layer, t!("Library layer"))
            .on_hover_text(t!(
                "Library blocks, and blocks of the drawing with the same name, go on the layer set for their folder in the Content Manager"
            ));
        if let Some(name) = goes_to.filter(|_| options.library_layer) {
            let text = egui::RichText::new(format!("\u{2192} {name}")).weak();
            ui.add(egui::Label::new(text).truncate());
        }
    });
}
