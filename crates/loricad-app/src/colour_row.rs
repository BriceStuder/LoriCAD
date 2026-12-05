//! One row for a colour the user may override: a swatch that opens the
//! picker, what it is now, and a button to go back to the default. The same
//! row serves every colour setting, so they read alike.

use eframe::egui;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

/// `#RRGGBB`.
pub fn hex(rgb: [u8; 3]) -> String {
    let [r, g, b] = rgb;
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Edit `value`, where `None` is the default `default`, described as
/// `default_text` while it is in force.
pub fn row(
    ui: &mut egui::Ui,
    theme: &Theme,
    value: &mut Option<[u8; 3]>,
    default: [u8; 3],
    default_text: &str,
    hover: &str,
) {
    ui.horizontal_wrapped(|ui| {
        let mut rgb = value.unwrap_or(default);
        if ui
            .color_edit_button_srgb(&mut rgb)
            .on_hover_text(hover)
            .changed()
        {
            *value = Some(rgb);
        }
        match value {
            Some(rgb) => ui.label(hex(*rgb)),
            None => ui.weak(format!("{default_text} ({})", hex(default))),
        };
        ui.add_enabled_ui(value.is_some(), |ui| {
            if widgets::secondary_button(ui, theme, &t!("Reset")).clicked() {
                *value = None;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::hex;

    #[test]
    fn hex_is_upper_case_and_padded() {
        assert_eq!(hex([0, 10, 255]), "#000AFF");
    }
}
