//! The "Layouts and plotting" group of Settings > Drafting, and the system
//! variable `LAYOUTMM` for its first choice.

use eframe::egui;
use loricad_commands::{SysVar, Value};
use loricad_ui::{key, widgets, Theme};

use crate::settings::Settings;
use crate::state::AppState;
use rust_i18n::t;

pub fn group(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    widgets::group_box(ui, theme, &t!("Layouts and plotting"), |ui| {
        ui.checkbox(&mut draft.layouts_in_mm, t!("Layouts always in mm"))
            .on_hover_text(t!(
                "Layouts are plotted 1:1. Turn off to set their plot scale and paper unit (LAYOUTMM)."
            ));
        ui.horizontal(|ui| {
            widgets::field_label(ui, theme, &t!("Default margins"));
            let margin = &mut draft.plot_margins_mm;
            widgets::number_field_width(ui, theme, margin, "mm", 0.1, 80.0);
            *margin = margin.clamp(0.0, 100.0);
        });
        ui.label(
            egui::RichText::new(
                t!("For PDF and SVG plots of a new drawing, and of a drawing whose printer is not on this computer."),
            )
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
        );
    });
}

pub fn variables() -> Vec<SysVar<AppState>> {
    vec![SysVar::int(
        "LAYOUTMM",
        key!("Layouts always in mm and plotted 1:1: 0 no, 1 yes"),
        (0, 1),
        |s: &AppState| Value::Int(i64::from(s.settings.layouts_in_mm)),
        |s, v| {
            s.settings.layouts_in_mm = v == Value::Int(1);
            Ok(())
        },
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layoutmm_is_the_choice_on_the_drafting_page() {
        let (table, mut state) = (crate::sysvars::table(), AppState::new());
        assert_eq!(table.get("LAYOUTMM", &state), Ok(Value::Int(1)));
        table.set("layoutmm", "0", &mut state).unwrap();
        assert!(!state.settings.layouts_in_mm);
        assert!(table.set("LAYOUTMM", "2", &mut state).is_err());
    }
}
