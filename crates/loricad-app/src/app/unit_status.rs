//! The drawing's unit in the status bar, beside the coordinates: always in
//! sight, in amber when the drawing has none, and changed from a menu. The
//! unit says what one drawing unit is (`INSUNITS`) and decides the hatch and
//! linetype sizes (`MEASUREMENT`); choosing one does not scale the drawing.

use eframe::egui;
use loricad_core::InsertUnits;
use loricad_ui::i18n::{tr, tr_in};
use loricad_ui::key;
use rust_i18n::t;

use super::LoriCADApp;

/// The colour of "Unitless": a drawing with no unit is worth noticing.
pub(crate) const UNITLESS: egui::Color32 = egui::Color32::from_rgb(235, 170, 40);

/// The units the menu offers, by `INSUNITS` code: the others are in the
/// UNITS dialog.
const COMMON: [i64; 6] = [4, 5, 6, 1, 2, 0];

/// What the menu picked.
enum Pick {
    Unit(InsertUnits),
    Dialog,
}

/// The unit as the status bar shows it: its short form ("mm", "po" in
/// French for inches), or "Unitless".
pub(crate) fn short_label(unit: InsertUnits) -> String {
    let key = match unit.code() {
        0 => return tr(key!("Unitless")).into_owned(),
        1 => key!("unit: in"),
        2 => key!("unit: ft"),
        8 => key!("unit: µin"),
        _ => return unit.abbreviation().to_owned(),
    };
    tr_in(key).into_owned()
}

impl LoriCADApp {
    /// The unit button and its menu.
    pub(super) fn unit_status(&mut self, ui: &mut egui::Ui) {
        let unit = self.state.units().insert;
        let color = if unit == InsertUnits::UNITLESS {
            UNITLESS
        } else {
            self.theme.colors.text_weak
        };
        let response = ui
            .add(
                egui::Button::new(egui::RichText::new(short_label(unit)).color(color)).frame(false),
            )
            .on_hover_text(t!("Drawing unit: %{unit}", unit = tr(unit.label())))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let pick = loricad_ui::menu::popup(
            ui,
            &self.theme,
            egui::Id::unique("status_unit_menu"),
            &response,
            220.0,
            |ui| {
                let note = t!("Says what the drawing is in; it is not scaled.");
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(note)
                            .small()
                            .color(self.theme.colors.text_weak),
                    )
                    .wrap(),
                );
                let mut pick = None;
                for code in COMMON {
                    let Some(choice) = InsertUnits::from_code(code) else {
                        continue;
                    };
                    let label = tr(choice.label());
                    if loricad_ui::menu::menu_row(ui, &self.theme, &label, choice == unit) {
                        pick = Some(Pick::Unit(choice));
                    }
                }
                ui.separator();
                if loricad_ui::menu::menu_row(ui, &self.theme, &t!("Unit settings..."), false) {
                    pick = Some(Pick::Dialog);
                }
                pick
            },
        );
        match pick {
            Some(Pick::Unit(choice)) => {
                let mut units = self.state.units();
                units.insert = choice;
                self.state.set_units(units);
            }
            Some(Pick::Dialog) => self.run("format.units"),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_bar_shows_a_short_unit() {
        let label = |code| short_label(InsertUnits::from_code(code).unwrap());
        assert_eq!(label(4), "mm");
        assert_eq!(label(1), "in");
        assert_eq!(label(0), "Unitless");
        assert!(COMMON.iter().all(|&c| InsertUnits::from_code(c).is_some()));
    }
}
