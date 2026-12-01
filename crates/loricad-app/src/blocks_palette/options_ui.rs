//! The insertion options under the thumbnails: scale X and Y (Y follows X
//! while Uniform is ticked), the angle or Rotate on screen, and Repeat
//! placement.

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

pub fn show(ui: &mut egui::Ui, options: &mut InsertOptions) {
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
}
