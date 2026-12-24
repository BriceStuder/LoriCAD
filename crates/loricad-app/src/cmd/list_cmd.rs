//! LIST: what the selected objects are, on the command line: kind, layer, the
//! properties set on them and the rows the Properties panel shows; then what
//! plugins say they are, with the fields they declare. Changes nothing.

use loricad_commands::{Cancelled, Editor, Wording};
use loricad_core::block::plain_lines;
use loricad_core::{Attr, Document, Entity, EntityId, Object};
use loricad_ui::key;
use serde_json::Value;

use crate::plugins::{data_of, Catalogue, ObjectKind};
use crate::power_select::{shown, Prop};
use crate::properties;

/// Most objects written out: the command line keeps only so many lines.
const LISTED_MAX: usize = 50;

pub fn list_objects(ed: &mut Editor) -> Result<(), Cancelled> {
    let ids = ed.pickset_or_select(key!("Select objects"))?;
    let catalogue = ed.context().get::<Catalogue>().unwrap_or_default();
    let count = ids.len();
    let lines = ed.read(move |doc| {
        let objects = ids.iter().take(LISTED_MAX).filter_map(|id| doc.object(*id));
        Vec::from_iter(objects.flat_map(|o| about(doc, &catalogue, o)))
    })?;
    for line in lines {
        ed.say(line);
    }
    if count > LISTED_MAX {
        let more = (count - LISTED_MAX).to_string();
        ed.say(Wording::new(
            key!("%{count} more objects are not listed."),
            &[("count", &more)],
        ));
    }
    Ok(())
}

/// A line under an object. The label is translated, the value is not.
fn line(label: &str, value: &str) -> Wording {
    Wording::new("  %{label}: %{value}", &[("value", value)]).part("label", Wording::plain(label))
}

/// The same with a label that is somebody's own word.
fn own_line(label: &str, value: &str) -> Wording {
    Wording::new(
        "  %{label}: %{value}",
        &[("label", label), ("value", value)],
    )
}

fn about(document: &Document, catalogue: &Catalogue, object: &Object) -> Vec<Wording> {
    let entity = &object.entity;
    let read = |prop| shown(document, object, prop).unwrap_or_default();
    let mut lines = vec![Wording::new(
        key!("%{kind}, on layer %{layer}"),
        &[("layer", &read(Prop::Layer))],
    )
    .part("kind", Wording::plain(entity.kind().title()))];
    let attrs = &object.attrs;
    let set = [
        (attrs.color != Attr::ByLayer, Prop::Color),
        (attrs.linetype != Attr::ByLayer, Prop::Linetype),
        (attrs.lineweight != Attr::ByLayer, Prop::Lineweight),
        (attrs.linetype_scale != 1.0, Prop::LinetypeScale),
    ];
    for (_, prop) in set.into_iter().filter(|(set, _)| *set) {
        lines.push(line(&prop.label(&[]), &read(prop)));
    }
    match entity {
        Entity::Insert(insert) => lines.push(line(key!("Name"), &insert.block.name)),
        Entity::Text(text) => lines.push(line(key!("Contents"), &text.contents)),
        Entity::MText(text) => {
            let contents = plain_lines(&text.contents).replace('\n', " / ");
            lines.push(line(key!("Contents"), &contents));
        }
        _ => {}
    }
    for row in properties::rows(entity) {
        if let Some(value) = shown(document, object, Prop::Field(row.field)) {
            lines.push(line(row.label, &value));
        }
    }
    if let Entity::Insert(insert) = entity {
        let attributes = insert.attributes.iter();
        lines.extend(attributes.map(|a| own_line(&a.tag, &a.value.display())));
    }
    for kind in catalogue.all_of(document, object.id) {
        lines.extend(made_by(document, object.id, kind));
    }
    lines
}

/// What the plugin of `kind` says of the object.
fn made_by(document: &Document, id: EntityId, kind: &ObjectKind) -> Vec<Wording> {
    let mut lines = vec![Wording::new(
        "%{name} (%{plugin})",
        &[("name", &kind.decl.name), ("plugin", &kind.plugin_name)],
    )];
    let data = kind.on(document, id).and_then(data_of).unwrap_or_default();
    for field in &kind.decl.field {
        let label = &field.label;
        lines.push(match data.get(&field.key).filter(|v| field.takes(v)) {
            Some(Value::String(text)) => own_line(label, text),
            Some(Value::Bool(on)) => {
                let word = if *on { key!("Yes") } else { key!("No") };
                Wording::new("  %{label}: %{value}", &[("label", label)])
                    .part("value", Wording::plain(word))
            }
            Some(value) => own_line(label, &value.to_string()),
            None => own_line(label, "-"),
        });
    }
    lines
}

#[cfg(test)]
#[path = "list_cmd_tests.rs"]
mod tests;
