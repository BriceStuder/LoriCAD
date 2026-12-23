//! The plugin's own data a running command reads and changes: what it keeps
//! on objects (with their type), the objects it finds by that data, and its
//! one entry on the drawing. Changes are held, with the command's edits, until
//! it finishes; what the command reads already sees them.

use std::collections::{BTreeSet, HashMap};

use loricad_api::ids::WireId;
use loricad_api::plugin_data_ops::{RefLists, FIND_PAGE_BYTES, FIND_PAGE_MAX};
use loricad_api::plugin_ops::EXT_SETS_MAX;
use loricad_api::write::Target;
use loricad_api::{ApiError, ErrorCode};
use loricad_commands::{Cancelled, Editor, SetDrawingExt, SetExt, Transaction};
use loricad_core::{EntityId, EXT_VALUE_MAX};
use serde_json::{json, Value};

use super::call_refs::{size, Alive, Entry};
use super::call_set::{is_newer, Set};
use super::object_decl::ObjectDecl;
use super::port::Wanted;
use crate::automation::resolve_target;

fn cancelled() -> ApiError {
    ApiError::new(ErrorCode::Cancelled, "The user cancelled the command.")
}

/// What a plugin asks to keep on an object.
#[derive(Debug)]
pub struct ExtChange {
    /// Nothing, or `null`, forgets the entry.
    pub value: Option<Value>,
    /// `None` keeps the type the object has.
    pub object_type: Option<String>,
    /// `None` keeps the references it has.
    pub refs: Option<RefLists>,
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

pub(super) fn parsed(text: &str) -> Value {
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
    Held(Entry),
}

/// The data changes a command holds.
#[derive(Default)]
pub(super) struct HeldData {
    /// What the plugin's manifest declares.
    objects: Vec<ObjectDecl>,
    sets: Vec<Set>,
    /// `Some` once the command changed its drawing entry (`Some(None)`
    /// removes it).
    drawing: Option<Option<String>>,
}

impl HeldData {
    /// Nothing held yet, for a plugin that declares `objects`.
    pub(super) fn new(objects: &[ObjectDecl]) -> Self {
        Self {
            objects: objects.to_vec(),
            ..Self::default()
        }
    }

    pub(super) fn objects(&self) -> &[ObjectDecl] {
        &self.objects
    }

    /// The version `entry` is in and whether that is too new to change.
    fn version(&self, entry: &Entry) -> (u32, bool) {
        let version = entry.data_version;
        let newer = is_newer(&self.objects, entry.object_type.as_deref(), version);
        (version, newer)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.sets.is_empty() && self.drawing.is_none()
    }

    /// The held changes to `target`, applied in order over `entry`.
    fn over(&self, target: &Target, entry: Option<Entry>) -> Option<Entry> {
        self.sets
            .iter()
            .filter(|set| set.target == *target)
            .fold(entry, |entry, set| set.over(entry, &self.objects))
    }

    /// What the plugin keeps on an object (`live` already checked a name),
    /// as `{value, type, refs, data_version, read_only}`; `null` and no
    /// references when there is none.
    pub(super) fn get(
        &self,
        ed: &Editor,
        owner: &str,
        target: Target,
        alive: &Alive,
    ) -> Result<Value, ApiError> {
        let kept = match &target {
            Target::Ref { .. } => None,
            Target::Id { entity_id } => {
                let (id, owner) = (EntityId(entity_id.0), owner.to_owned());
                ed.read(move |doc| doc.ext_entry(id, &owner).map(|e| Entry::of(doc, e)))
                    .map_err(|Cancelled| cancelled())?
            }
        };
        Ok(match self.over(&target, kept) {
            Some(entry) => {
                let (data_version, read_only) = self.version(&entry);
                json!({
                    "value": parsed(&entry.data),
                    "type": entry.object_type,
                    "refs": alive.refs(&entry.refs),
                    "data_version": data_version,
                    "read_only": read_only,
                })
            }
            None => json!({
                "value": null, "type": null, "refs": {}, "data_version": null, "read_only": false,
            }),
        })
    }

    /// Hold a change to what the plugin keeps on an object (whose target the
    /// caller checked).
    pub(super) fn set(&mut self, target: Target, change: ExtChange) -> Result<(), ApiError> {
        if self.sets.len() >= EXT_SETS_MAX {
            return Err(ApiError::new(
                ErrorCode::PayloadTooLarge,
                format!("A command may change the data of at most {EXT_SETS_MAX} objects."),
            ));
        }
        let data = as_text(change.value, "an object")?;
        if data.is_none() && change.refs.as_ref().is_some_and(|r| !r.is_empty()) {
            return Err(ApiError::new(
                ErrorCode::InvalidArguments,
                "References are kept with a value: give one, such as {}.",
            ));
        }
        self.sets.push(Set {
            target,
            data,
            object_type: change.object_type,
            refs: change.refs,
        });
        Ok(())
    }

    /// One page of the objects carrying the plugin's data (of a type, or
    /// unreviewed, if so wanted) as the drawing will be when the command finishes: objects
    /// in the drawing by id, then those this command added, in the order it
    /// first tagged them.
    pub(super) fn find(
        &self,
        ed: &Editor,
        owner: &str,
        alive: &Alive,
        wanted: Wanted,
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
        type Listed = (u64, Option<String>, usize, bool);
        type Kept = (Vec<Listed>, HashMap<u64, Entry>);
        let (kept, before): Kept = ed
            .read(move |doc| {
                let kept = doc
                    .ext_entries_of(&who)
                    .map(|(id, e)| {
                        let size = size(e.data.len(), e.refs.values().map(Vec::len));
                        (
                            id.0,
                            e.object_type.clone(),
                            size,
                            doc.is_unreviewed(id, &who),
                        )
                    })
                    .collect();
                let before = held_ids
                    .iter()
                    .filter_map(|id| {
                        let entry = doc.ext_entry(EntityId(*id), &who)?;
                        Some((*id, Entry::of(doc, entry)))
                    })
                    .collect();
                (kept, before)
            })
            .map_err(|Cancelled| cancelled())?;
        // An object whose data this command sets is seen to by that.
        let mut all: Vec<(Found, Option<String>, Source, bool)> = Vec::new();
        for (id, kind, len, unreviewed) in kept {
            if !held.contains(&Found::Id(id)) {
                all.push((Found::Id(id), kind, Source::Drawing(len), unreviewed));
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
                Found::Ref(_, name) if alive.targets.is_live(name) => (
                    Target::Ref {
                        client_ref: name.clone(),
                    },
                    None,
                ),
                Found::Ref(..) => continue,
            };
            if let Some(entry) = self.over(&target, start) {
                all.push((key, entry.object_type.clone(), Source::Held(entry), false));
            }
        }
        let offset = wanted.offset;
        all.retain(|(key, kind, _, unreviewed)| {
            let of_type = wanted.object_type.is_none() || *kind == wanted.object_type;
            let wanted = of_type && (*unreviewed || !wanted.unreviewed);
            let there = !matches!(key, Found::Id(id) if alive.deleted.contains(id));
            wanted && there
        });
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let mut page = Vec::new();
        let mut bytes = 0;
        for item in all.iter().skip(offset) {
            let len = match &item.2 {
                Source::Drawing(len) => *len,
                Source::Held(entry) => entry.size(),
            };
            if !page.is_empty() && (page.len() >= FIND_PAGE_MAX || bytes + len > FIND_PAGE_BYTES) {
                break;
            }
            bytes += len;
            page.push(item);
        }
        let to_read: Vec<EntityId> = page
            .iter()
            .filter_map(|(key, _, source, _)| match (key, source) {
                (Found::Id(id), Source::Drawing(_)) => Some(EntityId(*id)),
                _ => None,
            })
            .collect();
        let who = owner.to_owned();
        let read: HashMap<u64, Entry> = ed
            .read(move |doc| {
                to_read
                    .iter()
                    .filter_map(|id| Some((id.0, Entry::of(doc, doc.ext_entry(*id, &who)?))))
                    .collect()
            })
            .map_err(|Cancelled| cancelled())?;
        let objects: Vec<Value> = page
            .iter()
            .map(|(key, kind, source, unreviewed)| {
                let entry = match (key, source) {
                    (_, Source::Held(entry)) => Some(entry),
                    (Found::Id(id), Source::Drawing(_)) => read.get(id),
                    (Found::Ref(..), Source::Drawing(_)) => None,
                };
                let (data_version, read_only) = entry.map_or((1, false), |e| self.version(e));
                let mut item = json!({
                    "data_version": data_version,
                    "read_only": read_only,
                    "type": kind,
                    "unreviewed": unreviewed,
                    "value": entry.map_or(Value::Null, |e| parsed(&e.data)),
                    "refs": entry.map_or_else(|| json!({}), |e| alive.refs(&e.refs)),
                });
                match key {
                    Found::Id(id) => item["entity_id"] = json!(WireId(*id)),
                    Found::Ref(_, name) => item["client_ref"] = json!(name),
                }
                item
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
                let doc = tx.document();
                let entry = set.kept((id, owner), &self.objects, doc, added)?;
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
