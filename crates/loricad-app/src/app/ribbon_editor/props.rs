//! The properties strip of the Customize Ribbon dialog: the label and icon of
//! the button picked in the tree, and the label of a dropdown.

use eframe::egui;
use loricad_ui::i18n::tr_in;
use loricad_ui::{icon_set, icons};
use rust_i18n::t;

use crate::ribbon_overlay::{Kind, Props};

/// What was changed in the strip.
pub(super) enum Change {
    Label(String),
    /// An icon by name, or the button's own.
    Icon(Option<String>),
    IconOnly(bool),
    /// Large (true) or small.
    Large(bool),
}

/// The search typed in the icon list.
#[derive(Default)]
pub(super) struct Strip {
    search: String,
}

fn glyph_of(name: &str) -> Option<char> {
    icons::ALL.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

impl Strip {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, props: Option<&Props>) -> Option<Change> {
        ui.strong(t!("Properties"));
        let Some(props) = props else {
            ui.weak(t!(
                "Pick a button to change its label and icon, or a dropdown for its label."
            ));
            return None;
        };
        let mut change = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Label"));
            let mut text = props.label.clone();
            let hint = tr_in(&props.default_label).into_owned();
            let edit = egui::TextEdit::singleline(&mut text)
                .hint_text(hint)
                .desired_width(150.0);
            if ui.add(edit).changed() {
                change = Some(Change::Label(text));
            }
            if let Some(large) = props.large {
                ui.label(t!("Size"));
                for (is_large, text) in [(true, t!("Large")), (false, t!("Small"))] {
                    if ui.selectable_label(large == is_large, text).clicked() && large != is_large {
                        change = Some(Change::Large(is_large));
                    }
                }
            }
            if props.kind == Kind::Dropdown {
                return;
            }
            ui.label(t!("Icon"));
            change = self.icon_list(ui, props).or(change.take());
            if let Kind::Cell { icon_only } = props.kind {
                let mut only = icon_only;
                if ui.checkbox(&mut only, t!("Icon only")).changed() {
                    change = Some(Change::IconOnly(only));
                }
            }
        });
        change
    }

    fn icon_list(&mut self, ui: &mut egui::Ui, props: &Props) -> Option<Change> {
        let current = if props.icon.is_empty() {
            &props.default_icon
        } else {
            &props.icon
        };
        if let Some(glyph) = glyph_of(current) {
            if let Some(image) = icon_set::image(ui.ctx(), glyph, 16.0) {
                ui.add(image);
            }
        }
        let shown = if props.icon.is_empty() {
            t!("Default").to_string()
        } else {
            props.icon.clone()
        };
        let mut change = None;
        egui::ComboBox::from_id_salt("ribbon-editor-icon")
            .selected_text(shown)
            .width(170.0)
            .show_ui(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text(t!("Search"))
                        .desired_width(160.0),
                );
                let needle = self.search.trim().to_uppercase().replace(' ', "_");
                egui::ScrollArea::vertical()
                    .id_salt("ribbon-editor-icons")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        if ui
                            .selectable_label(props.icon.is_empty(), t!("Default"))
                            .clicked()
                        {
                            change = Some(Change::Icon(None));
                        }
                        let found = icons::ALL.iter().filter(|(n, _)| n.contains(&needle));
                        for (name, glyph) in found.take(150) {
                            ui.horizontal(|ui| {
                                if let Some(image) = icon_set::image(ui.ctx(), *glyph, 16.0) {
                                    ui.add(image);
                                }
                                let on = props.icon == *name;
                                if ui.selectable_label(on, *name).clicked() {
                                    change = Some(Change::Icon(Some((*name).to_owned())));
                                }
                            });
                        }
                    });
            });
        change
    }
}
