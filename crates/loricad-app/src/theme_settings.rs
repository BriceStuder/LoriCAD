//! The Theme page of the Settings dialog: the palette and the colours the
//! canvas paints with. Edits the draft like the other pages.

use eframe::egui;
use loricad_ui::{widgets, Palette, Theme};
use rust_i18n::t;

use crate::settings::Settings;

/// Colours: the palette, the backgrounds and the crosshair's colour.
pub fn page(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    ui.columns(2, |cols| {
        widgets::group_box(&mut cols[0], theme, &t!("Color theme"), |ui| {
            for palette in Palette::ALL {
                ui.radio_value(
                    &mut draft.palette,
                    palette,
                    loricad_ui::i18n::tr(palette.label()),
                );
            }
            crate::canvas_style::settings_group(ui, theme, draft);
        });
        crate::paper_colour::settings_group(&mut cols[1], theme, draft);
        cols[1].add_space(6.0);
        widgets::group_box(&mut cols[1], theme, &t!("Crosshair colour"), |ui| {
            let mut custom = draft.crosshair_color.is_some();
            if ui.checkbox(&mut custom, t!("Choose a colour")).changed() {
                draft.crosshair_color = custom.then_some([215, 215, 215]);
            }
            if let Some(rgb) = &mut draft.crosshair_color {
                ui.color_edit_button_srgb(rgb);
            }
        });
    });
}
