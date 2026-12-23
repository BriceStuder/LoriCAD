//! What a plugin keeps on an object as its running command sees it: the
//! references name objects of the drawing by id and those the command added
//! by the name it gave them (`loricad_core::ExtRefs` holds ids alone).

use std::collections::{BTreeSet, HashMap};

use loricad_api::ids::WireId;
use loricad_api::plugin_data_ops::RefLists;
use loricad_api::write::Target;
use loricad_api::ApiError;
use loricad_core::{Document, EntityId, ExtEntry, ExtRefs};
use serde_json::{json, Value};

use crate::automation::{resolve_target, Targets};

/// About how long one reference is on the wire, for the size of a page.
const REF_BYTES: usize = 32;

/// An entry, with its references as the plugin names them.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub(super) data: String,
    pub(super) object_type: Option<String>,
    pub(super) refs: RefLists,
    pub(super) data_version: u32,
}

impl Entry {
    /// `entry` of `doc`, without references to objects that are gone.
    pub(super) fn of(doc: &Document, entry: &ExtEntry) -> Entry {
        let target = |id: EntityId| Target::Id {
            entity_id: WireId(id.0),
        };
        Entry {
            data: entry.data.clone(),
            object_type: entry.object_type.clone(),
            refs: (doc.live_refs(entry).into_iter())
                .map(|(name, ids)| (name, ids.into_iter().map(target).collect()))
                .collect(),
            data_version: entry.data_version,
        }
    }

    pub(super) fn size(&self) -> usize {
        size(self.data.len(), self.refs.values().map(Vec::len))
    }
}

/// How much an entry adds to a page of `plugin.find`.
pub(super) fn size(data: usize, lists: impl Iterator<Item = usize>) -> usize {
    data + REF_BYTES * lists.sum::<usize>()
}

/// Which objects a command can still name.
pub(super) struct Alive<'a> {
    pub(super) targets: &'a Targets,
    /// The objects of the drawing it deleted.
    pub(super) deleted: &'a BTreeSet<u64>,
}

impl Alive<'_> {
    fn has(&self, target: &Target) -> bool {
        match target {
            Target::Id { entity_id } => !self.deleted.contains(&entity_id.0),
            Target::Ref { client_ref } => self.targets.is_live(client_ref),
        }
    }

    /// `refs` for the plugin, without the objects its command deleted.
    pub(super) fn refs(&self, refs: &RefLists) -> Value {
        refs.iter()
            .map(|(name, list)| {
                let list: Vec<Value> = (list.iter().filter(|t| self.has(t)))
                    .map(|target| match target {
                        Target::Id { entity_id } => json!({ "entity_id": entity_id }),
                        Target::Ref { client_ref } => json!({ "client_ref": client_ref }),
                    })
                    .collect();
                (name.clone(), Value::Array(list))
            })
            .filter(|(_, list)| list.as_array().is_some_and(|l| !l.is_empty()))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }
}

/// `refs` as ids, once the command's objects are in the drawing; what the
/// command deleted after naming it is left out.
pub(super) fn resolved(
    refs: &RefLists,
    doc: &Document,
    added: &HashMap<String, EntityId>,
) -> Result<ExtRefs, ApiError> {
    let mut out = ExtRefs::new();
    for (name, list) in refs {
        let mut ids = Vec::with_capacity(list.len());
        for target in list {
            let id = resolve_target(target, added)?;
            if doc.contains(id) {
                ids.push(id);
            }
        }
        if !ids.is_empty() {
            out.insert(name.clone(), ids);
        }
    }
    Ok(out)
}
