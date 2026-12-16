//! The command list of the Customize Ribbon dialog: every button and control
//! the ribbon has, to search and add to the entry picked in the tree.

use eframe::egui;
use loricad_ui::i18n::tr_in;
use rust_i18n::t;

use crate::ribbon_overlay::Draft;

/// The search, the choice, and what is shown of the list.
#[derive(Default)]
pub(super) struct Palette {
    search: String,
    hidden_only: bool,
    chosen: Option<String>,
}

/// A command dragged from the list, to drop on the tree.
pub(super) struct Dragged(pub String);

/// What the list asks for.
pub(super) enum Ask {
    Nothing,
    /// Add this command where the tree's pick is.
    Add(String),
}

struct Entry {
    id: String,
    label: String,
    english: String,
    shown: bool,
}

fn entries(draft: &Draft) -> Vec<Entry> {
    let shown = draft.mentions();
    let items = draft.cat.items.iter().map(|i| (i.command, i.label));
    let controls = draft.cat.controls.iter().map(|c| (c.id, c.id));
    let mut found: Vec<Entry> = items
        .chain(controls)
        .map(|(id, label)| Entry {
            id: id.to_owned(),
            label: tr_in(label).into_owned(),
            english: label.rsplit(": ").next().unwrap_or(label).to_owned(),
            shown: shown.contains(id),
        })
        .collect();
    found.sort_by_key(|e| e.label.to_lowercase());
    found
}

impl Palette {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        theme: &loricad_ui::Theme,
        draft: &Draft,
        height: f32,
        can_add: bool,
    ) -> Ask {
        ui.strong(t!("Commands"));
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text(t!("Search"))
                .desired_width(ui.available_width()),
        );
        ui.checkbox(&mut self.hidden_only, t!("Not in the ribbon"));
        let needle = self.search.trim().to_lowercase();
        let mut ask = Ask::Nothing;
        super::framed(ui, theme, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("ribbon-editor-commands")
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let all = entries(draft);
                    let twice = |label: &str| all.iter().filter(|e| e.label == label).count() > 1;
                    let names: Vec<bool> = all.iter().map(|e| twice(&e.label)).collect();
                    for (entry, twice) in all.into_iter().zip(names) {
                        let found = needle.is_empty()
                            || [&entry.label, &entry.english, &entry.id]
                                .iter()
                                .any(|text| text.to_lowercase().contains(&needle));
                        if !found || (self.hidden_only && entry.shown) {
                            continue;
                        }
                        let on = self.chosen.as_deref() == Some(entry.id.as_str());
                        let mut text = entry.label.clone();
                        if twice {
                            text = format!("{text} [{}]", entry.id);
                        }
                        if !entry.shown {
                            text = format!("{text} ({})", t!("not shown"));
                        }
                        let button =
                            egui::Button::selectable(on, text).sense(egui::Sense::click_and_drag());
                        let response = ui.add(button).on_hover_text(&entry.id);
                        if response.drag_started() {
                            response.dnd_set_drag_payload(Dragged(entry.id.clone()));
                        }
                        if response.clicked() {
                            self.chosen = Some(entry.id.clone());
                        }
                        if response.double_clicked() && can_add {
                            ask = Ask::Add(entry.id);
                        }
                    }
                });
        });
        let chosen = self.chosen.clone();
        let add = ui.add_enabled(
            can_add && chosen.is_some(),
            egui::Button::new(t!("Add to Selected")),
        );
        if add.clicked() {
            if let Some(id) = chosen {
                ask = Ask::Add(id);
            }
        }
        ask
    }
}
