//! The Properties panel's sections for objects plugins made: a row for each
//! field the plugin's manifest declares (`plugins/object_decl.rs`), read from
//! the data the plugin keeps on the object. The user's change goes into that
//! data as one undo step, and the plugin reviews it like any other edit; so
//! the rows can be changed only while the plugin runs.

use std::sync::Arc;

use eframe::egui::{self, Align2, FontId, Rect, Sense, Ui};
use loricad_canvas::layer_cache::selection_hash;
use loricad_commands::{SetExt, Wording};
use loricad_core::{Document, EntityId, ExtEntry, Object, EXT_VALUE_MAX};
use loricad_ui::i18n::tr;
use loricad_ui::{key, Theme};
use rust_i18n::t;
use serde_json::{Map, Value};

use crate::attr_rows::{cell_combo, VARIES};
use crate::object_group::{takes, Group};
use crate::plugins::object_decl::{FieldDecl, FieldKind};
use crate::plugins::{Catalogue, Hub, ObjectKind};
use crate::properties_ui::{flag_cell, row_frame, section, text_cell};
use crate::state::{AppState, Doc};

/// A field's value over the objects shown.
#[derive(Clone, Debug, PartialEq)]
enum Shared {
    Varies,
    /// One of them has none, as data an older version wrote may not.
    Missing,
    Same(Value),
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    value: Shared,
    /// Every object has a value of the field's kind.
    fits: bool,
}

/// The rows of one declared type, in the order of its fields.
#[derive(Clone, Debug, PartialEq)]
struct Section {
    /// `"<plugin>:<type>"`.
    kind: &'static str,
    /// One of the objects has data a newer version of the plugin wrote.
    newer: bool,
    rows: Vec<Row>,
}

/// The field of a declared type the user changed, and what to.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldEdit {
    /// `"<plugin>:<type>"`.
    pub kind: &'static str,
    pub key: String,
    /// As typed or picked; `"true"` or `"false"` for a check box.
    pub typed: String,
}

/// What `kind`'s plugin keeps on `id`, if the object is of that type to it.
fn entry_on<'a>(document: &'a Document, id: EntityId, kind: &ObjectKind) -> Option<&'a ExtEntry> {
    let mut on = document.ext_on(id);
    let (_, entry) = on.find(|(owner, _)| *owner == kind.plugin)?;
    (entry.object_type.as_deref() == Some(&kind.decl.object_type)).then_some(entry)
}

fn object_of(entry: &ExtEntry) -> Option<Map<String, Value>> {
    match serde_json::from_str(&entry.data) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

fn row_of(field: &FieldDecl, data: &[Map<String, Value>]) -> Row {
    let values = || data.iter().map(|map| map.get(&field.key));
    let first = values().next().flatten();
    let value = match first {
        _ if values().any(|v| v.is_none()) => Shared::Missing,
        Some(first) if values().all(|v| v == Some(first)) => Shared::Same(first.clone()),
        _ => Shared::Varies,
    };
    let fits = values().all(|v| v.is_some_and(|v| field.takes(v)));
    Row { value, fits }
}

/// The sections for `shown`: the declared types every one of them is.
fn sections_of(catalogue: &Catalogue, document: &Document, shown: &[EntityId]) -> Vec<Section> {
    if shown.is_empty() || !document.has_ext() {
        return Vec::new();
    }
    let with_fields = catalogue
        .kinds()
        .iter()
        .filter(|k| !k.decl.field.is_empty());
    with_fields
        .filter_map(|kind| {
            let entries = shown.iter().map(|id| entry_on(document, *id, kind));
            let entries: Vec<&ExtEntry> = entries.collect::<Option<_>>()?;
            let data = entries.iter().map(|e| object_of(e).unwrap_or_default());
            let data: Vec<_> = data.collect();
            Some(Section {
                kind: kind.id,
                newer: (entries.iter()).any(|e| e.data_version > kind.decl.data_version),
                rows: (kind.decl.field.iter())
                    .map(|field| row_of(field, &data))
                    .collect(),
            })
        })
        .collect()
}

/// What the panel works out about the selection, kept while neither the
/// drawing, the selection nor the plugins change.
type Key = ((u64, u64), u64, usize);

fn key_of(doc: &Doc, catalogue: &Catalogue) -> Key {
    let selected = selection_hash(&doc.selection);
    (doc.session.draw_token(), selected, catalogue.stamp())
}

/// Which group each of `selected` is in.
pub fn groups(
    ctx: &egui::Context,
    doc: &Doc,
    catalogue: &Catalogue,
    selected: &[&Object],
) -> Arc<Vec<Group>> {
    let document = doc.session.document();
    let find = || {
        Arc::new(Vec::from_iter(
            selected.iter().map(|o| Group::of(catalogue, document, o)),
        ))
    };
    if !document.has_ext() {
        return find();
    }
    let (id, key) = (egui::Id::unique("plugin_groups"), key_of(doc, catalogue));
    let kept = ctx.data(|d| d.get_temp::<(Key, Arc<Vec<Group>>)>(id));
    if let Some((_, groups)) = kept.filter(|(k, _)| *k == key) {
        return groups;
    }
    let groups = find();
    ctx.data_mut(|d| d.insert_temp(id, (key, groups.clone())));
    groups
}

/// Draw the sections for `shown`, the objects of the selection that `filter`
/// leaves. Returns the change the user made.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    state: &AppState,
    shown: &[&Object],
    filter: Option<Group>,
) -> Option<FieldEdit> {
    type Kept = (Key, Option<Group>, Arc<Vec<Section>>);
    let (doc, catalogue) = (&state.docs[state.active], &state.automation.plugin_objects);
    if !doc.session.document().has_ext() {
        return None;
    }
    let (id, key) = (egui::Id::unique("plugin_sections"), key_of(doc, catalogue));
    let kept = ui.data(|d| d.get_temp::<Kept>(id));
    let sections = match kept.filter(|(k, f, _)| (*k, *f) == (key, filter)) {
        Some((_, _, sections)) => sections,
        None => {
            let ids: Vec<EntityId> = shown.iter().map(|o| o.id).collect();
            let found = Arc::new(sections_of(catalogue, doc.session.document(), &ids));
            ui.data_mut(|d| d.insert_temp(id, (key, filter, found.clone())));
            found
        }
    };
    let mut edit = None;
    for part in sections.iter() {
        let Some(kind) = catalogue.get(part.kind) else {
            continue;
        };
        let locked = locked(&state.automation.plugin_hub, kind, part.newer);
        let changed = section(ui, theme, &kind.decl.name, |ui| {
            let mut edit = None;
            for (field, row) in kind.decl.field.iter().zip(&part.rows) {
                let typed = field_row(ui, theme, part.kind, field, row, locked.as_deref());
                edit = typed.map(|t| (field.key.clone(), t)).or(edit);
            }
            edit
        });
        edit = changed
            .map(|(key, typed)| FieldEdit {
                kind: part.kind,
                key,
                typed,
            })
            .or(edit);
    }
    edit
}

/// Whether the plugin `id` runs and is ready to hear of a change.
fn runs(hub: &Hub, id: &str) -> bool {
    hub.port(id).is_some_and(|p| p.reviewing().is_some())
}

/// Why none of `kind`'s fields can be changed now, if so.
fn locked(hub: &Hub, kind: &ObjectKind, newer: bool) -> Option<String> {
    let plugin = &kind.plugin_name;
    if !runs(hub, &kind.plugin) {
        let why = t!(
            "%{plugin} is not running, so this cannot be changed.",
            plugin = plugin
        );
        return Some(why.into_owned());
    }
    newer.then(|| t!("A newer version of %{plugin} wrote this.", plugin = plugin).into_owned())
}

/// One field; returns what the user made of it.
fn field_row(
    ui: &mut Ui,
    theme: &Theme,
    kind: &'static str,
    field: &FieldDecl,
    row: &Row,
    locked: Option<&str>,
) -> Option<String> {
    let (label_cell, cell) = row_frame(ui, theme, &field.label);
    let id = egui::Id::unique(("plugin_field", kind, &field.key));
    ui.interact(label_cell, id.with("label"), Sense::hover())
        .on_hover_text(&field.label);
    let varies = tr(VARIES);
    let shown = match &row.value {
        Shared::Same(Value::String(text)) => text.clone(),
        Shared::Same(value) => value.to_string(),
        Shared::Missing | Shared::Varies => String::new(),
    };
    let editable = locked.is_none() && row.fits;
    if !editable {
        let why = locked.map_or_else(
            || t!("The object's data has no value here that can be changed."),
            |why| why.into(),
        );
        ui.interact(cell, id.with("why"), Sense::hover())
            .on_hover_text(why);
    }
    if field.kind == FieldKind::Checkbox && row.fits {
        let on = match &row.value {
            Shared::Same(value) => value.as_bool(),
            _ => None,
        };
        return flag_cell(ui, theme, cell, id, on, editable).map(|on| on.to_string());
    }
    let text = match row.value {
        Shared::Varies => &*varies,
        _ => &shown,
    };
    if !editable {
        paint_text(ui, theme, cell, text);
        return None;
    }
    if field.kind == FieldKind::Choice {
        let current = field.choices.iter().position(|c| *c == shown);
        let picked = cell_combo(ui, theme, id, cell, text, &field.choices, current)?;
        return field.choices.get(picked).cloned();
    }
    text_cell(ui, theme, cell, id, &shown)
}

/// A value that cannot be changed.
fn paint_text(ui: &Ui, theme: &Theme, cell: Rect, text: &str) {
    ui.painter_at(cell).text(
        cell.left_center() + egui::vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(theme.font_size_body),
        theme.colors.text_weak,
    );
}

/// `entry` with `value` under `key`, if it has a value there that `field` may
/// change and this is another one.
fn with_value(entry: &ExtEntry, field: &FieldDecl, value: &Value) -> Option<ExtEntry> {
    let mut data = object_of(entry)?;
    let slot = data.get_mut(&field.key).filter(|v| field.takes(v))?;
    if slot == value {
        return None;
    }
    *slot = value.clone();
    Some(ExtEntry {
        data: Value::Object(data).to_string(),
        ..entry.clone()
    })
}

impl AppState {
    /// Give the field every selected object of the type has (of `group`, when
    /// the panel is narrowed to one) the value typed: one undo step, which
    /// the plugin then reviews. Says why when it cannot.
    pub fn set_plugin_field(&mut self, edit: &FieldEdit, group: Option<Group>) {
        self.interrupt_command();
        if let Err(why) = self.change_plugin_field(edit, group) {
            self.set_message(why);
        }
    }

    fn change_plugin_field(
        &mut self,
        edit: &FieldEdit,
        group: Option<Group>,
    ) -> Result<(), Wording> {
        let catalogue = &self.automation.plugin_objects;
        let Some(kind) = catalogue.get(edit.kind) else {
            return Ok(());
        };
        let Some(field) = kind.decl.field.iter().find(|f| f.key == edit.key) else {
            return Ok(());
        };
        if !runs(&self.automation.plugin_hub, &kind.plugin) {
            return Err(Wording::new(
                key!("%{plugin} is not running, so this cannot be changed."),
                &[("plugin", &kind.plugin_name)],
            ));
        }
        let value = field.read(&edit.typed)?;
        let doc = &mut self.docs[self.active];
        let document = doc.session.document();
        let picked = doc.selection.iter().copied();
        let picked = crate::viewport_frames::as_shown(document, picked).into_iter();
        let changes: Vec<(EntityId, ExtEntry)> = picked
            .filter_map(|id| document.object(id))
            .filter(|o| takes(group, catalogue, document, o))
            .filter_map(|o| {
                let entry = entry_on(document, o.id, kind)?;
                let ours = entry.data_version <= kind.decl.data_version;
                let entry = ours.then(|| with_value(entry, field, &value))??;
                Some((o.id, entry))
            })
            .collect();
        if changes.is_empty() {
            return Ok(());
        }
        if changes.iter().any(|(_, e)| e.data.len() > EXT_VALUE_MAX) {
            return Err(Wording::new(
                key!("That is more than an object's data can hold."),
                &[],
            ));
        }
        let (label, plugin) = (field.label.clone(), kind.plugin.clone());
        let name = format!("Change {label}");
        let done = doc.session.transaction(&name, |tx| {
            for (id, entry) in changes {
                tx.perform(SetExt::by_user(id, &plugin, entry));
            }
            Ok::<_, std::convert::Infallible>(())
        });
        if let Err(never) = done {
            match never {}
        }
        let shown = match value {
            Value::Bool(true) => t!("Yes").into_owned(),
            Value::Bool(false) => t!("No").into_owned(),
            Value::String(text) => text,
            other => other.to_string(),
        };
        self.set_message(Wording::new(
            key!("%{label} set to %{value}"),
            &[("label", &label), ("value", &shown)],
        ));
        Ok(())
    }
}

#[cfg(test)]
#[path = "plugin_rows_tests.rs"]
mod tests;
