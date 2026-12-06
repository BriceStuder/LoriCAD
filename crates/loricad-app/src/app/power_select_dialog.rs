//! The Power Select dialog (POWERSELECT, also QSELECT): choose objects by
//! kind and one property. The search itself is `power_select.rs`.

use std::collections::BTreeSet;

use eframe::egui;
use loricad_core::{EntityId, EntityKind};
use loricad_ui::i18n::tr;
use loricad_ui::key;
use loricad_ui::{icons, widgets};

use super::LoriCADApp;
use crate::power_select::{self as ps, Operator, Prop, Scope};
use crate::text::plural;
use rust_i18n::t;

const WIDTH: f32 = 400.0;
const COMBO: f32 = 190.0;

/// The scope's name in the language of the interface.
fn scope_name(scope: Scope) -> String {
    let name = match scope {
        Scope::Drawing => key!("Entire drawing"),
        Scope::Selection => key!("Current selection"),
    };
    tr(name).into_owned()
}

impl LoriCADApp {
    /// The window opened by `select.power`.
    pub(super) fn power_select_window(&mut self, ctx: &egui::Context) {
        if self.state.command_dialogs.power_select.picking {
            // Back from picking the objects to search.
            if !self.state.command_running() {
                self.state.command_dialogs.power_select.picking = false;
                self.state.command_dialogs.power_select.open = true;
                if !self.state.selection().is_empty() {
                    self.state.command_dialogs.power_select.draft.scope = Scope::Selection;
                }
            }
            return;
        }
        if !self.state.command_dialogs.power_select.open {
            return;
        }
        let units = self.state.units();
        let selection: BTreeSet<EntityId> = self.state.selection().clone();
        let mut dialog = std::mem::take(&mut self.state.command_dialogs.power_select);
        let document = self.state.session().document();
        let draft = &mut dialog.draft;
        if selection.is_empty() {
            draft.scope = Scope::Drawing;
        }
        let kinds = ps::kinds_in(document, draft.scope, &selection);
        if draft.kind.is_some_and(|k| !kinds.contains(&k)) {
            draft.kind = None;
        }
        let props = ps::props_for(document, draft.scope, &selection, draft.kind);
        if !props.iter().any(|(p, _)| *p == draft.prop) {
            draft.prop = props.first().map_or(Prop::Layer, |(p, _)| *p);
        }
        if !draft.prop.operators().contains(&draft.operator) {
            draft.operator = Operator::Equals;
        }
        let values = ps::values_present(document, &units, draft, &selection);
        let now = (draft.scope, draft.kind, draft.prop);
        if dialog.shown != Some(now) {
            dialog.shown = Some(now);
            draft.value = values.first().cloned().unwrap_or_default();
        }
        let usable = ps::value_is_usable(&units, draft);
        let (mut open, mut ok, mut pick, mut cancel) = (true, false, false, false);
        let theme = &self.theme;
        widgets::dialog(ctx, theme, &t!("Power Select"), &mut open, WIDTH, |ui| {
            egui::Grid::new("power_select")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label(t!("Apply to:"));
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("ps_scope")
                            .width(COMBO)
                            .selected_text(scope_name(draft.scope))
                            .show_ui(ui, |ui| {
                                let drawing = Scope::Drawing;
                                ui.selectable_value(&mut draft.scope, drawing, scope_name(drawing));
                                ui.add_enabled_ui(!selection.is_empty(), |ui| {
                                    let picked = Scope::Selection;
                                    ui.selectable_value(
                                        &mut draft.scope,
                                        picked,
                                        scope_name(picked),
                                    )
                                });
                            });
                        pick = widgets::icon_button(
                            ui,
                            theme,
                            icons::POWER_SELECT_PICK,
                            key!("Select objects"),
                        )
                        .clicked();
                    });
                    ui.end_row();

                    ui.label(t!("Object type:"));
                    egui::ComboBox::from_id_salt("ps_kind")
                        .width(COMBO)
                        .selected_text(tr(draft.kind.map_or(key!("Multiple"), EntityKind::title)))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut draft.kind, None, t!("Multiple"));
                            for kind in &kinds {
                                ui.selectable_value(&mut draft.kind, Some(*kind), tr(kind.title()));
                            }
                        });
                    ui.end_row();

                    ui.label(t!("Properties:"));
                    egui::Frame::new()
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(150.0)
                                .min_scrolled_height(150.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(250.0);
                                    let layout =
                                        egui::Layout::top_down_justified(egui::Align::LEFT);
                                    ui.with_layout(layout, |ui| {
                                        for (prop, label) in &props {
                                            ui.selectable_value(&mut draft.prop, *prop, tr(label));
                                        }
                                    });
                                });
                        });
                    ui.end_row();

                    ui.label(t!("Operator:"));
                    egui::ComboBox::from_id_salt("ps_operator")
                        .width(COMBO)
                        .selected_text(tr(draft.operator.label()))
                        .show_ui(ui, |ui| {
                            for op in draft.prop.operators() {
                                ui.selectable_value(&mut draft.operator, *op, tr(op.label()));
                            }
                        });
                    ui.end_row();

                    ui.label(t!("Value:"));
                    ui.add_enabled_ui(draft.operator != Operator::All, |ui| {
                        if draft.prop.typed() || draft.operator == Operator::Wildcard {
                            let edit = egui::TextEdit::singleline(&mut draft.value);
                            ui.add(edit.desired_width(COMBO));
                        } else {
                            egui::ComboBox::from_id_salt("ps_value")
                                .width(COMBO)
                                .selected_text(tr(&draft.value).into_owned())
                                .show_ui(ui, |ui| {
                                    for v in &values {
                                        ui.selectable_value(&mut draft.value, v.clone(), tr(v));
                                    }
                                });
                        }
                    });
                    ui.end_row();
                });
            ui.add_space(8.0);
            widgets::group_box(ui, theme, &t!("How to apply:"), |ui| {
                ui.radio_value(&mut draft.include, true, t!("Include in new selection set"));
                ui.radio_value(
                    &mut draft.include,
                    false,
                    t!("Exclude from new selection set"),
                );
            });
            ui.add_space(6.0);
            ui.checkbox(&mut draft.append, t!("Append to current selection set"));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(usable, |ui| {
                    ok = widgets::primary_button(ui, theme, &t!("OK")).clicked();
                });
                if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        open &= !cancel;
        if ok {
            let document = self.state.session().document();
            let mut found: BTreeSet<EntityId> =
                ps::run(document, &units, &dialog.draft, &selection)
                    .into_iter()
                    .collect();
            if dialog.draft.append {
                found.extend(selection.iter().copied());
            }
            let count = plural(found.len(), "object");
            self.state.docs[self.state.active].selection = found;
            self.state.message = format!("Power Select: {count} selected");
            self.state.cmdline.say(self.state.message.clone());
            open = false;
        }
        if pick {
            self.state.docs[self.state.active].selection.clear();
            self.state.start_command("QSELECT", |ed| {
                let ids = ed.get_selection(key!("Select objects"))?;
                ed.select(ids);
                Ok(())
            });
            dialog.picking = true;
        } else {
            dialog.open = open;
        }
        self.state.command_dialogs.power_select = dialog;
    }
}
