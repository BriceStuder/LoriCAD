//! The Object Comparison Settings dialog OVERKILL opens once the objects are
//! chosen. OK runs it; Cancel cancels the command.

use eframe::egui;
use loricad_commands::{Reply, Wants};
use loricad_ui::widgets;

use super::LoriCADApp;
use rust_i18n::t;

const WIDTH: f32 = 400.0;

/// A row AutoCAD has that LoriCAD cannot act on yet: shown, switched off.
fn unavailable(ui: &mut egui::Ui, label: &str) {
    let mut off = false;
    ui.add_enabled(false, egui::Checkbox::new(&mut off, label))
        .on_disabled_hover_text(t!("LoriCAD does not have this yet."));
}

impl LoriCADApp {
    pub(super) fn overkill_window(&mut self, ctx: &egui::Context) {
        let wanted = self
            .state
            .waiting()
            .filter(|ask| ask.wants == Wants::OverkillDialog)
            .map(|ask| ask.overkill);
        let Some(start) = wanted else {
            self.state.command_dialogs.overkill = None;
            return;
        };
        if self.state.command_dialogs.overkill.is_none() {
            self.state.command_dialogs.overkill = start;
        }
        let Some(mut draft) = self.state.command_dialogs.overkill else {
            return;
        };
        let (mut open, mut ok, mut cancel) = (true, false, false);
        let theme = &self.theme;
        widgets::dialog(
            ctx,
            theme,
            &t!("Delete Duplicate Objects"),
            &mut open,
            WIDTH,
            |ui| {
                widgets::group_box(ui, theme, &t!("Object Comparison Settings"), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(t!("Tolerance:"));
                        ui.add(
                            egui::DragValue::new(&mut draft.tolerance)
                                .range(0.0..=1.0e9)
                                .speed(0.000_001)
                                .fixed_decimals(6),
                        );
                    });
                    ui.add_space(4.0);
                    ui.label(t!("Ignore object property:"));
                    let ignore = &mut draft.ignore;
                    egui::Grid::new("overkill_ignore")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.checkbox(&mut ignore.color, t!("Color"));
                            unavailable(ui, &t!("Thickness"));
                            ui.end_row();
                            ui.checkbox(&mut ignore.layer, t!("Layer"));
                            unavailable(ui, &t!("Transparency"));
                            ui.end_row();
                            ui.checkbox(&mut ignore.linetype, t!("Linetype"));
                            unavailable(ui, &t!("Plot style"));
                            ui.end_row();
                            ui.checkbox(&mut ignore.linetype_scale, t!("Linetype scale"));
                            unavailable(ui, &t!("Material"));
                            ui.end_row();
                            ui.checkbox(&mut ignore.lineweight, t!("Lineweight"));
                            ui.end_row();
                        });
                });
                ui.add_space(6.0);
                widgets::group_box(ui, theme, &t!("Options"), |ui| {
                    ui.checkbox(
                        &mut draft.optimize_polylines,
                        t!("Optimize segments within polylines"),
                    );
                    ui.indent("overkill_polyline", |ui| {
                        unavailable(ui, &t!("Ignore polyline segment widths"));
                        unavailable(ui, &t!("Do not break polylines"));
                    });
                    ui.checkbox(
                        &mut draft.overlapping,
                        t!("Combine co-linear objects that partially overlap"),
                    );
                    ui.checkbox(
                        &mut draft.end_to_end,
                        t!("Combine co-linear objects when aligned end to end"),
                    );
                    ui.checkbox(
                        &mut draft.maintain_associative,
                        t!("Maintain associative objects"),
                    );
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ok = widgets::primary_button(ui, theme, &t!("OK")).clicked();
                    if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            },
        );
        open &= !cancel;
        if ok {
            self.state.command_dialogs.overkill = None;
            self.state.reply(Reply::Overkill(draft));
        } else if !open {
            self.state.command_dialogs.overkill = None;
            self.state.cancel_command();
        } else {
            self.state.command_dialogs.overkill = Some(draft);
        }
    }
}
