//! The Attribute Definition dialog ATTDEF opens, laid out as AutoCAD's: the
//! modes and the insertion point on the left, the attribute and its text
//! settings on the right. OK hands the draft back to the command, which asks
//! for the point; Cancel ends the command.

use eframe::egui;
use loricad_commands::{Reply, Wants};
use loricad_core::block::attribute_draft::{DefinitionDraft, Justification};
use loricad_core::TextStyleId;
use loricad_ui::i18n::tr;
use loricad_ui::{key, widgets};
use rust_i18n::t;

use super::LoriCADApp;

const WIDTH: f32 = 560.0;
/// How the two columns share the body: the left one takes this much of the room
/// they have between them.
const LEFT_SHARE: f32 = 0.4;
/// The space between the two columns.
const COLUMN_GAP: f32 = 8.0;

/// A control AutoCAD has that LoriCAD cannot act on yet, shown switched
/// off; `label` and `why` are English, marked with `key!`.
fn unavailable(ui: &mut egui::Ui, label: &str, why: &str) {
    let mut off = false;
    ui.add_enabled(false, egui::Checkbox::new(&mut off, tr(label)))
        .on_disabled_hover_text(tr(why));
}

fn number(ui: &mut egui::Ui, value: &mut f64, enabled: bool) {
    ui.add_enabled(
        enabled,
        egui::DragValue::new(value)
            .speed(0.1)
            .fixed_decimals(4)
            .range(-1.0e9..=1.0e9),
    );
}

impl LoriCADApp {
    pub(super) fn attribute_definition_window(&mut self, ctx: &egui::Context) {
        let wanted = self
            .state
            .waiting()
            .filter(|ask| ask.wants == Wants::AttributeDefinitionDialog)
            .map(|ask| ask.attribute_definition.clone());
        let Some(start) = wanted else {
            self.state.command_dialogs.definition = None;
            return;
        };
        if self.state.command_dialogs.definition.is_none() {
            self.state.command_dialogs.definition = start.map(|d| *d);
        }
        let Some(mut draft) = self.state.command_dialogs.definition.take() else {
            return;
        };
        let styles: Vec<(TextStyleId, String)> = self
            .state
            .session()
            .document()
            .text_styles()
            .iter()
            .map(|s| (s.id, s.name.clone()))
            .collect();
        let problem = draft.problem();
        let (mut open, mut ok, mut cancel) = (true, false, false);
        let theme = &self.theme;
        widgets::dialog(
            ctx,
            theme,
            &t!("Attribute Definition"),
            &mut open,
            WIDTH,
            |ui| {
                ui.horizontal_top(|ui| {
                    // What the body has, less the gaps, shared between the columns.
                    let room =
                        ui.available_width() - COLUMN_GAP - 2.0 * ui.spacing().item_spacing.x;
                    let left = (room * LEFT_SHARE).floor();
                    ui.vertical(|ui| {
                        ui.set_width(left);
                        modes(ui, theme, &mut draft);
                        ui.add_space(6.0);
                        insertion(ui, theme, &mut draft);
                    });
                    ui.add_space(COLUMN_GAP);
                    ui.vertical(|ui| {
                        ui.set_width(room - left);
                        attribute(ui, theme, &mut draft);
                        ui.add_space(6.0);
                        text_settings(ui, theme, &mut draft, &styles);
                    });
                });
                ui.add_space(4.0);
                unavailable(
                    ui,
                    key!("Align below previous attribute definition"),
                    key!("LoriCAD does not have this yet."),
                );
                ui.add_space(6.0);
                // Nothing is said about a tag before one is typed.
                if let Some(why) = problem.as_ref().filter(|_| !draft.tag.trim().is_empty()) {
                    ui.colored_label(ui.visuals().error_fg_color, tr(why));
                }
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(problem.is_none(), |ui| {
                        ok = widgets::primary_button(ui, theme, &t!("OK")).clicked();
                    });
                    cancel = widgets::secondary_button(ui, theme, &t!("Cancel")).clicked();
                    ui.add_enabled_ui(false, |ui| {
                        widgets::secondary_button(ui, theme, &t!("Help"));
                    });
                });
            },
        );
        open &= !cancel;
        if ok {
            self.state
                .reply(Reply::AttributeDefinition(Box::new(draft)));
        } else if !open {
            self.state.cancel_command();
        } else {
            self.state.command_dialogs.definition = Some(draft);
        }
    }
}

fn modes(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut DefinitionDraft) {
    widgets::group_box(ui, theme, &t!("Mode"), |ui| {
        ui.checkbox(&mut draft.invisible, t!("Invisible"));
        ui.checkbox(&mut draft.constant, t!("Constant"));
        // A constant attribute is never asked for, so it is not verified or preset.
        ui.add_enabled(
            !draft.constant,
            egui::Checkbox::new(&mut draft.verify, t!("Verify")),
        );
        ui.add_enabled(
            !draft.constant,
            egui::Checkbox::new(&mut draft.preset, t!("Preset")),
        );
        ui.checkbox(&mut draft.lock_position, t!("Lock position"));
        ui.checkbox(&mut draft.multiline, t!("Multiple lines"));
    });
}

fn insertion(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut DefinitionDraft) {
    widgets::group_box(ui, theme, &t!("Insertion Point"), |ui| {
        ui.checkbox(&mut draft.on_screen, t!("Specify on-screen"));
        let typed = !draft.on_screen;
        egui::Grid::new("attdef_point")
            .num_columns(2)
            .show(ui, |ui| {
                ui.add_enabled(typed, egui::Label::new("X:"));
                number(ui, &mut draft.x, typed);
                ui.end_row();
                ui.add_enabled(typed, egui::Label::new("Y:"));
                number(ui, &mut draft.y, typed);
                ui.end_row();
                // The drawing is flat.
                ui.add_enabled(false, egui::Label::new("Z:"));
                let mut z = 0.0;
                number(ui, &mut z, false);
                ui.end_row();
            });
    });
}

fn attribute(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut DefinitionDraft) {
    widgets::group_box(ui, theme, &t!("Attribute"), |ui| {
        egui::Grid::new("attdef_attribute")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label(t!("Tag:"));
                let tag = ui.add(
                    egui::TextEdit::singleline(&mut draft.tag).desired_width(ui.available_width()),
                );
                if !tag.has_focus() && draft.tag.is_empty() {
                    tag.request_focus();
                }
                ui.end_row();
                ui.add_enabled(!draft.constant, egui::Label::new(t!("Prompt:")));
                ui.add_enabled(
                    !draft.constant,
                    egui::TextEdit::singleline(&mut draft.prompt)
                        .desired_width(ui.available_width()),
                );
                ui.end_row();
                ui.label(t!("Default:"));
                if draft.multiline {
                    // Enter starts a new line of the default.
                    ui.add(
                        egui::TextEdit::multiline(&mut draft.default_value)
                            .desired_rows(3)
                            .desired_width(ui.available_width()),
                    );
                } else {
                    widgets::field_row(ui, &mut draft.default_value, |ui| {
                        ui.add_enabled(false, egui::Button::new("\u{2630}"))
                            .on_disabled_hover_text(t!("Fields are not evaluated yet."));
                    });
                }
                ui.end_row();
            });
    });
}

fn text_settings(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut DefinitionDraft,
    styles: &[(TextStyleId, String)],
) {
    widgets::group_box(ui, theme, &t!("Text Settings"), |ui| {
        egui::Grid::new("attdef_text")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label(t!("Justification:"));
                egui::ComboBox::from_id_salt("attdef_justification")
                    .width(ui.available_width())
                    .selected_text(tr(draft.justification.label()))
                    .show_ui(ui, |ui| {
                        for j in Justification::ALL {
                            ui.selectable_value(&mut draft.justification, j, tr(j.label()));
                        }
                    });
                ui.end_row();
                ui.label(t!("Text style:"));
                let shown = styles
                    .iter()
                    .find(|(id, _)| *id == draft.style)
                    .map_or("?", |(_, name)| name.as_str());
                egui::ComboBox::from_id_salt("attdef_style")
                    .width(ui.available_width())
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (id, name) in styles {
                            ui.selectable_value(&mut draft.style, *id, name);
                        }
                    });
                ui.end_row();
                ui.label("");
                unavailable(
                    ui,
                    key!("Annotative"),
                    key!("Annotative text is not built yet."),
                );
                ui.end_row();
                ui.label(t!("Text height:"));
                ui.horizontal(|ui| {
                    number(ui, &mut draft.height, true);
                    pick_button(ui);
                });
                ui.end_row();
                ui.label(t!("Rotation:"));
                ui.horizontal(|ui| {
                    number(ui, &mut draft.rotation, true);
                    pick_button(ui);
                });
                ui.end_row();
                // Only multiline text wraps.
                let lines = draft.multiline;
                ui.add_enabled(lines, egui::Label::new(t!("Boundary width:")));
                ui.horizontal(|ui| {
                    number(ui, &mut draft.boundary_width, lines);
                    pick_button(ui);
                });
                ui.end_row();
            });
    });
}

/// The button that picks a size or angle on the screen.
fn pick_button(ui: &mut egui::Ui) {
    ui.add_enabled(false, egui::Button::new("\u{271B}"))
        .on_disabled_hover_text(t!(
            "Picking on the screen from this dialog is not built yet."
        ));
}
