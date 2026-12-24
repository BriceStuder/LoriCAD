//! The menu behind a right-click on the scale zones' button: automatic sizing,
//! fitting to the zones and the active zone.

use eframe::egui;
use rust_i18n::t;

use super::{LoriCADApp, ROW_HEIGHT};

/// The active zone, ticked: a click releases it. Without one, how to choose it.
fn active_zone_row(ui: &mut egui::Ui, state: &mut crate::state::AppState) {
    let open = state.has_drawings();
    let label = open.then(|| state.active_zone_label()).flatten();
    let mut on = label.is_some();
    let words = match &label {
        Some(zone) => t!("Active zone: %{zone}", zone = zone),
        None => t!("No active zone"),
    };
    let shown = state.settings.show_scale_zones;
    let enabled = on && shown && !state.command_running();
    let help = match shown {
        true => t!("Double-click a zone's label to make it the active one: it is used even where a smaller zone overlaps it. Double-click it again to release it."),
        false => t!("Show the scale zones first."),
    };
    let row = ui
        .add_enabled(enabled, egui::Checkbox::new(&mut on, words))
        .on_hover_text(t!("Untick to release it."))
        .on_disabled_hover_text(help);
    if row.clicked() {
        state.release_active_zone();
    }
}

impl LoriCADApp {
    /// Whether the drawing's annotations take their size from the zones, the
    /// command that fits those already drawn, and the active zone, to release
    /// it when its label is out of sight; opened by a right-click on their
    /// button. It stays open when ticked, to show what it did, and cannot be
    /// while the zones are hidden.
    pub(super) fn scale_zone_menu(
        &mut self,
        ui: &egui::Ui,
        anchor: &egui::Response,
        clicked: &mut Option<&'static str>,
    ) {
        const SIZING: &str = "view.zone_sizing";
        self.menu_above(ui, "scale_zone_menu", 230.0, anchor, |app, ui| {
            ui.set_min_height(ROW_HEIGHT);
            let mut on = app.registry.is_checked(SIZING, &app.state);
            let enabled = app.registry.is_enabled(SIZING, &app.state);
            let label = t!("Automatic sizing");
            let row = ui
                .add_enabled(enabled, egui::Checkbox::new(&mut on, label))
                .on_hover_text(t!(
                    "Text, dimensions and leaders take their size from the zone they are begun in. Saved in the drawing."
                ))
                .on_disabled_hover_text(t!("Show the scale zones first."));
            if row.clicked() {
                *clicked = Some(SIZING);
            }
            let here = enabled && app.state.space().layout().is_none();
            let fit = ui
                .add_enabled(here, egui::Button::new(t!("Fit annotations to their zone")))
                .on_hover_text(t!(
                    "Select text, dimensions and leaders: each takes the scale of the zone it is in and keeps its size on paper (ZONESCALE)."
                ))
                .on_disabled_hover_text(t!("Show the scale zones first, in the Model tab."));
            if fit.clicked() {
                *clicked = Some("annotate.zone_scale");
            }
            active_zone_row(ui, &mut app.state);
            fit.clicked()
        });
    }
}
