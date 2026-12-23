//! The plugin's own data a running command reads and changes: what it keeps
//! on objects (with their type), the objects it finds by that data, and its
//! one entry on the drawing. Changes are held, with the command's edits, until
//! it finishes; what the command reads already sees them.

use std::collections::{BTreeSet, HashMap};

use loricad_api::ids::WireId;
use loricad_api::plugin_data_ops::{FIND_PAGE_BYTES, FIND_PAGE_MAX};
use loricad_api::plugin_ops::EXT_SETS_MAX;
use loricad_api::write::Target;
use loricad_api::{ApiError, ErrorCode};
use loricad_commands::{Cancelled, Editor, SetDrawingExt, SetExt, Transaction};
use loricad_core::{EntityId, ExtEntry, EXT_VALUE_MAX};
use serde_json::{json, Value};

use crate::automation::{resolve_target, Targets};

fn cancelled() -> ApiError {
    ApiError::new(ErrorCode::Cancelled, "The user cancelled the command.")
}

/// A held change of what the plugin keeps on one object.
struct Set {
    target: Target,
    /// `None` forgets the entry.
    data: Option<String>,
    /// `None` keeps the type the object has.
    object_type: Option<String>,
}

impl Set {
    /// `entry` as it is after this change.
    fn over(&self, entry: Option<ExtEntry>) -> Option<ExtEntry> {
        let data = self.data.clone()?;
        let object_type = self
            .object_type
            .clone()
            .or_else(|| entry.and_then(|e| e.object_type));
        Some(ExtEntry { data, object_type })
    }
}

/// Any JSON as the text kept for it, `None` for nothing or `null`.
fn as_text(value: Option<Value>, what: &str) -> Result<Option<String>, ApiError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let text = value.to_string();
            if text.len() > EXT_VALUE_MAX {
                return Err(ApiError::new(
                    ErrorCode::PayloadTooLarge,
                    format!("What a plugin keeps on {what} is at most {EXT_VALUE_MAX} bytes."),
                ));
            }
            Ok(Some(text))
        }
    }
}

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

/// An object `find` lists: in the drawing, or added by this command (with
/// when the command first tagged it, which orders them).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Found {
    Id(u64),
    Ref(usize, String),
}

/// Where a found entry's data is: still only in the drawing (how long it is),
/// or held by this command.
enum Source {
    Drawing(usize),
    Held(ExtEntry),
}

/// The data changes a command holds.
#[derive(Default)]
pub(super) struct HeldData {
    sets: Vec<Set>,
    /// `Some` once the command changed its drawing entry (`Some(None)`
    /// removes it).
    drawing: Option<Option<String>>,
}

impl HeldData {
    pub(super) fn is_empty(&self) -> bool {
        self.sets.is_empty() && self.drawing.is_none()
    }

    /// The held changes to `target`, applied in order over `entry`.
    fn over(&self, target: &Target, entry: Option<ExtEntry>) -> Option<ExtEntry> {
        self.sets
            .iter()
            .filter(|set| set.target == *target)
            .fold(entry, |entry, set| set.over(entry))
    }

    /// What the plugin keeps on an object (`live` already checked a name),
    /// as `{value, type}`; both `null` when there is none.
    pub(super) fn get(&self, ed: &Editor, owner: &str, target: Target) -> Result<Value, ApiError> {
        let kept = match &target {
            Target::Ref { .. } => None,
            Target::Id { entity_id } => {
                let (id, owner) = (EntityId(entity_id.0), owner.to_owned());
                ed.read(move |doc| doc.ext_entry(id, &owner).cloned())
                    .map_err(|Cancelled| cancelled())?
            }
        };
        Ok(match self.over(&target, kept) {
            Some(entry) => json!({ "value": parsed(&entry.data), "type": entry.object_type }),
            None => json!({ "value": null, "type": null }),
        })
    }

    /// Hold a change to what the plugin keeps on an object (whose target the
    /// caller checked).
    pub(super) fn set(
        &mut self,
        target: Target,
        value: Option<Value>,
        object_type: Option<String>,
    ) -> Result<(), ApiError> {
        if self.sets.len() >= EXT_SETS_MAX {
            return Err(ApiError::new(
                ErrorCode::PayloadTooLarge,
                format!("A command may change the data of at most {EXT_SETS_MAX} objects."),
            ));
        }
        let data = as_text(value, "an object")?;
        self.sets.push(Set {
            target,
            data,
            object_type,
        });
        Ok(())
    }

    /// One page of the objects carrying the plugin's data (of `object_type`,
    /// if given) as the drawing will be when the command finishes: objects
    /// in the drawing by id, then those this command added, in the order it
    /// first tagged them.
    pub(super) fn find(
        &self,
        ed: &Editor,
        owner: &str,
        targets: &Targets,
        deleted: &BTreeSet<u64>,
        object_type: Option<String>,
        offset: usize,
    ) -> Result<Value, ApiError> {
        let mut first: HashMap<&str, usize> = HashMap::new();
        let held: BTreeSet<Found> = self
            .sets
            .iter()
            .map(|set| match &set.target {
                Target::Id { entity_id } => Found::Id(entity_id.0),
                Target::Ref { client_ref } => {
                    let order = first.len();
                    let order = *first.entry(client_ref.as_str()).or_insert(order);
                    Found::Ref(order, client_ref.clone())
                }
            })
            .collect();
        let held_ids: Vec<u64> = held
            .iter()
            .filter_map(|key| match key {
                Found::Id(id) => Some(*id),
                Found::Ref(..) => None,
            })
            .collect();
        let who = owner.to_owned();
        type Kept = (Vec<(u64, Option<String>, usize)>, HashMap<u64, ExtEntry>);
        let (kept, before): Kept = ed
            .read(move |doc| {
                let kept = doc
                    .ext_entries_of(&who)
                    .map(|(id, e)| (id.0, e.object_type.clone(), e.data.len()))
                    .collect();
                let before = held_ids
                    .iter()
                    .filter_map(|id| doc.ext_entry(EntityId(*id), &who).map(|e| (*id, e.clone())))
                    .collect();
                (kept, before)
            })
            .map_err(|Cancelled| cancelled())?;
        let mut all: Vec<(Found, Option<String>, Source)> = Vec::new();
        for (id, kind, len) in kept {
            if !held.contains(&Found::Id(id)) {
                all.push((Found::Id(id), kind, Source::Drawing(len)));
            }
        }
        for key in held {
            let (target, start) = match &key {
                Found::Id(id) => (
                    Target::Id {
                        entity_id: WireId(*id),
                    },
                    before.get(id).cloned(),
                ),
                Found::Ref(_, name) if targets.is_live(name) => (
                    Target::Ref {
                        client_ref: name.clone(),
                    },
                    None,
                ),
                Found::Ref(..) => continue,
            };
            if let Some(entry) = self.over(&target, start) {
                all.push((key, entry.object_type.clone(), Source::Held(entry)));
            }
        }
        all.retain(|(key, kind, _)| {
            let wanted = object_type.is_none() || *kind == object_type;
            let there = !matches!(key, Found::Id(id) if deleted.contains(id));
            wanted && there
        });
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let mut page = Vec::new();
        let mut bytes = 0;
        for item in all.iter().skip(offset) {
            let len = match &item.2 {
                Source::Drawing(len) => *len,
                Source::Held(entry) => entry.data.len(),
            };
            if !page.is_empty() && (page.len() >= FIND_PAGE_MAX || bytes + len > FIND_PAGE_BYTES) {
                break;
            }
            bytes += len;
            page.push(item);
        }
        let wanted: Vec<EntityId> = page
            .iter()
            .filter_map(|(key, _, source)| match (key, source) {
                (Found::Id(id), Source::Drawing(_)) => Some(EntityId(*id)),
                _ => None,
            })
            .collect();
        let who = owner.to_owned();
        let texts: HashMap<u64, String> = ed
            .read(move |doc| {
                wanted
                    .iter()
                    .filter_map(|id| doc.ext_get(*id, &who).map(|t| (id.0, t.to_owned())))
                    .collect()
            })
            .map_err(|Cancelled| cancelled())?;
        let objects: Vec<Value> = page
            .iter()
            .map(|(key, kind, source)| {
                let value = match (key, source) {
                    (_, Source::Held(entry)) => parsed(&entry.data),
                    (Found::Id(id), Source::Drawing(_)) => {
                        texts.get(id).map_or(Value::Null, |t| parsed(t))
                    }
                    (Found::Ref(..), Source::Drawing(_)) => Value::Null,
                };
                match key {
                    Found::Id(id) => {
                        json!({ "entity_id": WireId(*id), "type": kind, "value": value })
                    }
                    Found::Ref(_, name) => {
                        json!({ "client_ref": name, "type": kind, "value": value })
                    }
                }
            })
            .collect();
        let end = offset + page.len();
        let next = (end < all.len()).then_some(end);
        Ok(json!({ "objects": objects, "next": next }))
    }

    /// What the plugin keeps on the drawing, as it will be.
    pub(super) fn drawing_get(&self, ed: &Editor, owner: &str) -> Result<Value, ApiError> {
        let text = match &self.drawing {
            Some(held) => held.clone(),
            None => {
                let owner = owner.to_owned();
                ed.read(move |doc| doc.drawing_ext(&owner).map(str::to_owned))
                    .map_err(|Cancelled| cancelled())?
            }
        };
        Ok(json!({ "value": text.as_deref().map_or(Value::Null, parsed) }))
    }

    pub(super) fn drawing_set(&mut self, value: Option<Value>) -> Result<(), ApiError> {
        self.drawing = Some(as_text(value, "the drawing")?);
        Ok(())
    }

    /// Put the held changes in the transaction, after the command's edits
    /// (which named the objects in `added`).
    pub(super) fn apply(
        self,
        tx: &mut Transaction,
        owner: &str,
        added: &HashMap<String, EntityId>,
    ) -> Result<(), ApiError> {
        for set in &self.sets {
            let id = resolve_target(&set.target, added)?;
            // An object the command deleted after tagging keeps nothing.
            if tx.document().contains(id) {
                let entry = set.over(tx.document().ext_entry(id, owner).cloned());
                tx.perform(SetExt::new(id, owner, entry));
            }
        }
        if let Some(value) = self.drawing {
            if tx.document().drawing_ext(owner) != value.as_deref() {
                tx.perform(SetDrawingExt::new(owner, value));
            }
        }
        Ok(())
    }
}
