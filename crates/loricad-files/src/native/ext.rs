//! What plugins keep in a drawing: an entry on an object (`ext`, with the
//! plugin's type for it when it gave one) and one on the drawing itself
//! (`drawing_ext`). Both lists, and an entry's `type`, are left out when
//! empty, so a drawing without plugin data is written as it was before them.

use loricad_core::{is_ext_type, Document, EntityId, ExtEntry, EXT_OWNER_MAX, EXT_VALUE_MAX};
use serde::{Deserialize, Serialize};

/// One thing a plugin keeps on an object.
#[derive(Serialize, Deserialize)]
pub(super) struct ExtDto {
    entity: u64,
    owner: String,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    object_type: Option<String>,
    data: String,
}

/// What a plugin keeps on the drawing.
#[derive(Serialize, Deserialize)]
pub(super) struct DrawingExtDto {
    owner: String,
    data: String,
}

pub(super) fn of_objects(document: &Document) -> Vec<ExtDto> {
    document
        .ext_entries()
        .into_iter()
        .map(|(id, owner, entry)| ExtDto {
            entity: id.0,
            owner: owner.to_owned(),
            object_type: entry.object_type.clone(),
            data: entry.data.clone(),
        })
        .collect()
}

pub(super) fn of_drawing(document: &Document) -> Vec<DrawingExtDto> {
    document
        .drawing_ext_entries()
        .map(|(owner, data)| DrawingExtDto {
            owner: owner.to_owned(),
            data: data.to_owned(),
        })
        .collect()
}

fn fits(owner: &str, data: &str) -> bool {
    owner.chars().count() <= EXT_OWNER_MAX && data.len() <= EXT_VALUE_MAX
}

/// Put the entries in `document`. One too large, or with a type that is not a
/// plain word, is left out (its type alone, when only that is wrong), as
/// another program's mistake should not stop the drawing from opening.
pub(super) fn load(document: &mut Document, objects: Vec<ExtDto>, drawing: Vec<DrawingExtDto>) {
    for entry in objects {
        if fits(&entry.owner, &entry.data) {
            let object_type = entry.object_type.filter(|t| is_ext_type(t));
            let value = ExtEntry {
                data: entry.data,
                object_type,
            };
            document.set_ext(EntityId(entry.entity), &entry.owner, Some(value));
        }
    }
    for entry in drawing {
        if fits(&entry.owner, &entry.data) {
            document.set_drawing_ext(&entry.owner, Some(entry.data));
        }
    }
}
