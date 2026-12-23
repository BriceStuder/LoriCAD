//! One held change of what a plugin keeps on an object, and what a change may
//! not do: write over data a newer version of the plugin wrote, or give an
//! object a type that is not declared for its kind.

use std::collections::HashMap;

use loricad_api::plugin_data_ops::RefLists;
use loricad_api::write::Target;
use loricad_api::{ApiError, ErrorCode};
use loricad_commands::{Cancelled, Editor};
use loricad_core::{Document, EntityId, ExtEntry};

use super::call_refs::{resolved, Entry};
use super::object_decl::{declared, version_of, ObjectDecl};

/// A held change of what the plugin keeps on one object.
pub(super) struct Set {
    pub(super) target: Target,
    /// `None` forgets the entry.
    pub(super) data: Option<String>,
    /// `None` keeps the type the object has.
    pub(super) object_type: Option<String>,
    /// `None` keeps the references it has.
    pub(super) refs: Option<RefLists>,
}

impl Set {
    /// `entry` as it is after this change by a plugin that declares `objects`.
    pub(super) fn over(&self, entry: Option<Entry>, objects: &[ObjectDecl]) -> Option<Entry> {
        let data = self.data.clone()?;
        let (kind, refs) = entry.map(|e| (e.object_type, e.refs)).unwrap_or_default();
        let object_type = self.object_type.clone().or(kind);
        Some(Entry {
            data,
            data_version: version_of(objects, object_type.as_deref()),
            object_type,
            refs: self.refs.clone().unwrap_or(refs),
        })
    }

    /// The same for the entry the drawing has on `id`. References kept as they are
    /// keep even those to erased objects, which an undo may bring back.
    pub(super) fn kept(
        &self,
        (id, owner): (EntityId, &str),
        objects: &[ObjectDecl],
        doc: &Document,
        added: &HashMap<String, EntityId>,
    ) -> Result<Option<ExtEntry>, ApiError> {
        let before = doc.ext_entry(id, owner);
        if let Some(before) = before {
            not_newer(objects, before)?;
        }
        let Some(data) = self.data.clone() else {
            return Ok(None);
        };
        let before = before.cloned().unwrap_or_default();
        if self.object_type != before.object_type {
            can_carry(objects, self.object_type.as_deref(), doc, id)?;
        }
        let object_type = self.object_type.clone().or(before.object_type);
        Ok(Some(ExtEntry {
            data,
            data_version: version_of(objects, object_type.as_deref()),
            object_type,
            refs: match &self.refs {
                Some(refs) => resolved(refs, doc, added)?,
                None => before.refs,
            },
        }))
    }
}

/// Whether a plugin that declares `objects` is older than the one that wrote
/// `data_version` of a type: it may read the entry and not change it.
pub(super) fn is_newer(
    objects: &[ObjectDecl],
    object_type: Option<&str>,
    data_version: u32,
) -> bool {
    data_version > version_of(objects, object_type)
}

/// Refuse to change an entry a newer version of the plugin wrote.
fn not_newer(objects: &[ObjectDecl], entry: &ExtEntry) -> Result<(), ApiError> {
    if !is_newer(objects, entry.object_type.as_deref(), entry.data_version) {
        return Ok(());
    }
    Err(ApiError::new(
        ErrorCode::InvalidArguments,
        "A newer version of this plugin wrote that object's data, so this one can only read it.",
    )
    .detail("data_version", entry.data_version))
}

/// Refuse a type on a kind of object it was not declared for.
fn can_carry(
    objects: &[ObjectDecl],
    object_type: Option<&str>,
    doc: &Document,
    id: EntityId,
) -> Result<(), ApiError> {
    match (declared(objects, object_type), doc.get(id)) {
        (Some(decl), Some(entity)) if !decl.may_be_on(entity.kind()) => Err(ApiError::new(
            ErrorCode::InvalidArguments,
            format!(
                "The type {:?} goes on {} (carriers in plugin.toml), not on this object.",
                decl.object_type,
                decl.carriers.join(", ")
            ),
        )),
        _ => Ok(()),
    }
}

/// Refuse to set data on `id` when it is not in the drawing or what is there
/// cannot be changed.
pub(super) fn may_set(
    ed: &Editor,
    id: EntityId,
    owner: &str,
    objects: &[ObjectDecl],
) -> Result<(), ApiError> {
    let owner = owner.to_owned();
    let before = ed
        .read(move |doc| doc.contains(id).then(|| doc.ext_entry(id, &owner).cloned()))
        .map_err(|Cancelled| {
            ApiError::new(ErrorCode::Cancelled, "The user cancelled the command.")
        })?;
    match before {
        None => Err(ApiError::new(
            ErrorCode::InvalidArguments,
            "There is no object with that id in this drawing.",
        )),
        Some(before) => before.map_or(Ok(()), |b| not_newer(objects, &b)),
    }
}
