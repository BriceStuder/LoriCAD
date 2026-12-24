//! The Pattern row of the Properties panel, at the top of the Geometry
//! section when every object shown is a hatch of a named pattern: the
//! pattern's name ("Varies" when they differ). A click opens the list of the
//! Hatch Creation gallery (built-in and library patterns, by group); picking
//! one gives every hatch shown that pattern, keeping its angle, scale and
//! origin, as one undo step.

use eframe::egui::{self, Align2, FontId, Sense, Ui};
use loricad_commands::ModifyEntities;
use loricad_core::hatch::{HatchFill, HatchPattern, PatternType};
use loricad_core::Entity;
use loricad_ui::i18n::tr;
use loricad_ui::{icons, key, Theme};
use rust_i18n::t;

use crate::attr_rows::VARIES;
use crate::hatch_choices::{entries, Entry};
use crate::hatch_gradient::GradientMemory;
use crate::hatch_memory::{note_used, pattern_def, FillChoice};
use crate::object_group::{takes, Group};
use crate::properties_ui::{row_frame, Edit};
use crate::state::AppState;
use loricad_commands::Wording;

/// The pattern the hatches share: `None` when an entity is not a hatch of a
/// named pattern (solid, user-defined, gradient), `Some(None)` when they
/// have different patterns.
pub fn shared_name<'a>(entities: &[&'a Entity]) -> Option<Option<&'a str>> {
    let mut names = entities.iter().map(|e| match e {
        Entity::Hatch(h) => match &h.fill {
            HatchFill::Pattern(p) if p.pattern_type != PatternType::UserDefined => {
                Some(p.name.as_str())
            }
            _ => None,
        },
        _ => None,
    });
    let first = names.next()??;
    let mut same = true;
    for name in names {
        same &= name?.eq_ignore_ascii_case(first);
    }
    Some(same.then_some(first))
}

/// Draws the row when every entity shown is a hatch of a named pattern, and
/// its list when open. Returns the pattern picked, for the hatches of kind
/// `kind` (the panel's type filter).
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    entities: &[&Entity],
    state: &AppState,
    kind: Option<Group>,
) -> Option<Edit> {
    let name = shared_name(entities)?;
    let library = &state.defaults().library;
    let (label, cell) = row_frame(ui, theme, &t!("Pattern"));
    let id = ui.make_persistent_id("hatch_pattern_row");
    let response = ui
        .interact(label.union(cell), id, Sense::click())
        .on_hover_text(t!("Choose another pattern"));
    let c = &theme.colors;
    if response.hovered() {
        ui.painter().rect_filled(cell.shrink(1.0), 2.0, c.hover);
    }
    let varies = tr(VARIES);
    ui.painter().text(
        cell.left_center() + egui::vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        name.unwrap_or(&varies),
        FontId::proportional(theme.font_size_body),
        c.text,
    );
    loricad_ui::icon_set::paint(
        ui.painter(),
        cell.right_center() - egui::vec2(10.0, 0.0),
        Align2::CENTER_CENTER,
        icons::DROPDOWN_ARROW,
        12.0,
        c.text_weak,
    );
    let open_id = id.with("open");
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
    if open {
        let offered: Vec<Entry> = entries(library)
            .into_iter()
            .filter(Entry::is_pattern)
            .collect();
        let chosen = FillChoice::Named(name.unwrap_or_default().to_uppercase());
        let shown = (&chosen, &GradientMemory::default());
        let (picked, still_open) =
            crate::hatch_gallery::list(ui, theme, id, cell.left_bottom(), &offered, shown);
        // A press on the row itself is left to its click, which toggles.
        open = (still_open || response.hovered()) && picked.is_none();
        if let Some(name) = picked {
            ui.data_mut(|d| d.insert_temp(open_id, false));
            return Some(Edit::HatchPattern { name, kind });
        }
    }
    if response.clicked() {
        open = !open;
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
    None
}

impl AppState {
    /// Gives the selected hatches of a named pattern (of kind `kind`, when
    /// the panel is narrowed to one) the pattern `name`, keeping their angle,
    /// scale and origin.
    pub fn set_hatch_pattern(&mut self, name: &str, kind: Option<Group>) {
        self.interrupt_command();
        let defaults = self.defaults().clone();
        let library = &defaults.library;
        let Some(def) = pattern_def(library, name) else {
            return;
        };
        let catalogue = &self.automation.plugin_objects;
        let doc = &mut self.docs[self.active];
        let metric = doc.session.document().units().metric();
        let def = def.for_drawing(metric);
        let mut changes = Vec::new();
        for &id in &doc.selection {
            let document = doc.session.document();
            let object = document.object(id);
            let Some(object) = object.filter(|o| takes(kind, catalogue, document, o)) else {
                continue;
            };
            let Entity::Hatch(h) = &object.entity else {
                continue;
            };
            let HatchFill::Pattern(p) = &h.fill else {
                continue;
            };
            if p.pattern_type == PatternType::UserDefined {
                continue;
            }
            let Ok(new) = HatchPattern::from_definition(
                &def,
                PatternType::Predefined,
                p.scale_or_spacing,
                p.angle,
                p.origin,
            ) else {
                continue;
            };
            let mut next = (**h).clone();
            next.fill = HatchFill::Pattern(new);
            if next != **h {
                changes.push((id, Entity::Hatch(Box::new(next))));
            }
        }
        if changes.is_empty() {
            return;
        }
        doc.session
            .perform(ModifyEntities::new("Change Pattern".to_owned(), changes));
        let shown = def.name.to_uppercase();
        note_used(library, &FillChoice::Named(shown.clone()));
        let said = Wording::new(key!("%{label} set to %{value}"), &[("value", &shown)]);
        self.set_message(said.part("label", Wording::plain(key!("Pattern"))));
    }
}
