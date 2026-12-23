//! What plugins keep in a drawing: an entry on an object (`ext`, with the
//! plugin's type for it when it gave one) and one on the drawing itself
//! (`drawing_ext`). Both lists, and an entry's `type`, `refs` (the objects it
//! refers to, those still in the drawing), `data_version` (when it is not 1)
//! and `unreviewed` mark, are left out when empty, so a drawing without plugin data is written as it was before
//! them.

use std::collections::BTreeMap;

use loricad_core::{
    is_ext_type, Document, EntityId, ExtEntry, ExtRefs, EXT_OWNER_MAX, EXT_REFS_MAX,
    EXT_REF_LISTS_MAX, EXT_VALUE_MAX,
};
use serde::{Deserialize, Serialize};

/// One thing a plugin keeps on an object.
#[derive(Serialize, Deserialize)]
pub(super) struct ExtDto {
    entity: u64,
    owner: String,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    object_type: Option<String>,
    data: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    refs: BTreeMap<String, Vec<u64>>,
    #[serde(default = "first", skip_serializing_if = "is_first")]
    data_version: u32,
    /// The object was edited and the plugin has not looked at it since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unreviewed: bool,
}

fn first() -> u32 {
    1
}

fn is_first(version: &u32) -> bool {
    *version == first()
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
            refs: (document.live_refs(entry).into_iter())
                .map(|(name, ids)| (name, ids.into_iter().map(|id| id.0).collect()))
                .collect(),
            data_version: entry.data_version,
            unreviewed: document.is_unreviewed(id, owner),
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

/// The references of an entry that can be kept: lists with a plain word for a
/// name, to objects that are in the drawing, up to the most an entry may have.
fn refs_from(document: &Document, lists: BTreeMap<String, Vec<u64>>) -> ExtRefs {
    let mut left = EXT_REFS_MAX;
    lists
        .into_iter()
        .filter(|(name, _)| is_ext_type(name))
        .map(|(name, ids)| {
            let ids: Vec<EntityId> = (ids.into_iter().map(EntityId))
                .filter(|id| document.contains(*id))
                .take(left)
                .collect();
            left -= ids.len();
            (name, ids)
        })
        .filter(|(_, ids)| !ids.is_empty())
        .take(EXT_REF_LISTS_MAX)
        .collect()
}

/// Put the entries in `document`. One too large, or with a type that is not a
/// plain word, is left out (its type or its bad references alone, when only
/// those are wrong), as
/// another program's mistake should not stop the drawing from opening.
pub(super) fn load(document: &mut Document, objects: Vec<ExtDto>, drawing: Vec<DrawingExtDto>) {
    for entry in objects {
        if fits(&entry.owner, &entry.data) {
            let object_type = entry.object_type.filter(|t| is_ext_type(t));
            let value = ExtEntry {
                data: entry.data,
                object_type,
                refs: refs_from(document, entry.refs),
                data_version: entry.data_version.max(first()),
            };
            let id = EntityId(entry.entity);
            document.set_ext(id, &entry.owner, Some(value));
            if entry.unreviewed {
                document.mark_unreviewed(id, &entry.owner);
            }
        }
    }
    for entry in drawing {
        if fits(&entry.owner, &entry.data) {
            document.set_drawing_ext(&entry.owner, Some(entry.data));
        }
    }
}
