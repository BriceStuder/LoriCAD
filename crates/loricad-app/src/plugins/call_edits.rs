//! What a plugin command asks to change, held until the plugin says it is
//! done: entities from `plugin.add`, the batch operations of `plugin.edit`
//! (add with a `client_ref`, patch, replace, delete) and the data it keeps
//! (`call_data.rs`). Each step is checked as it arrives, so a mistake is the plugin's to
//! hear about at once, and a step that fails changes nothing that is held.
//! [`commit`] then makes them all one undo step, in the order they were asked.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use loricad_api::convert::{attributes_from, entity_from_new, is_writable, patch_entity};
use loricad_api::ids::WireId;
use loricad_api::insert_new::insert_of;
use loricad_api::plugin_ops::ENTITIES_MAX;
use loricad_api::write::{NewEntity, NewGeometry, Operation, Target};
use loricad_api::{ApiError, ErrorCode};
use loricad_commands::{AmendError, Cancelled, Editor, Transaction};
use loricad_core::{BlockDef, Document, EntityId};
use serde_json::Value;

use super::blocks::{named_in, PluginBlocks};
use super::call_data::{ExtChange, HeldData};
use super::call_refs::Alive;
use super::port::Wanted;
use crate::automation::{add_new_entity, run_operation, Targets};
use crate::space_unit::LayoutsInMm;

fn cancelled() -> ApiError {
    ApiError::new(ErrorCode::Cancelled, "The user cancelled the command.")
}

fn too_many() -> ApiError {
    ApiError::new(
        ErrorCode::PayloadTooLarge,
        format!("A command may add or change at most {ENTITIES_MAX} entities."),
    )
}

/// One held change to the drawing's objects.
enum Held {
    /// From `plugin.add`: no name.
    Add(NewEntity),
    Op(Operation),
}

/// Everything the command has asked to change so far.
#[derive(Default)]
pub(super) struct Pending {
    edits: Vec<Held>,
    data: HeldData,
    /// The plugin's own blocks its inserts name.
    blocks: PluginBlocks,
    targets: Targets,
    /// Objects of the drawing a held operation deletes.
    deleted: BTreeSet<u64>,
    added: usize,
}

impl Pending {
    /// Nothing held yet, for a plugin whose blocks are in `blocks`.
    pub(super) fn new(blocks: Option<std::path::PathBuf>) -> Self {
        Self {
            blocks: PluginBlocks::new(blocks),
            ..Self::default()
        }
    }

    /// How many entities the command adds.
    pub(super) fn added(&self) -> usize {
        self.added
    }

    /// Hold entities from `plugin.add`.
    pub(super) fn add(&mut self, ed: &Editor, list: Vec<NewEntity>) -> Result<(), ApiError> {
        if self.edits.len() + list.len() > ENTITIES_MAX {
            return Err(too_many());
        }
        let own = self
            .blocks
            .prepare(ed, list.iter().filter_map(|e| inserted(&e.geometry)))?;
        let check = list.clone();
        ed.read(move |doc| check.iter().try_for_each(|e| check_new(doc, e, &own)))
            .map_err(|Cancelled| cancelled())??;
        self.added += list.len();
        self.edits.extend(list.into_iter().map(Held::Add));
        Ok(())
    }

    /// Hold the operations of `plugin.edit`, all or none of them.
    pub(super) fn edit(&mut self, ed: &Editor, ops: Vec<Operation>) -> Result<(), ApiError> {
        if self.edits.len() + ops.len() > ENTITIES_MAX {
            return Err(too_many());
        }
        let own = self.blocks.prepare(ed, ops.iter().filter_map(named_in))?;
        let (check, mut targets) = (ops.clone(), self.targets.clone());
        let targets = ed
            .read(move |doc| {
                for (index, op) in check.iter().enumerate() {
                    check_op(doc, &mut targets, op, &own)
                        .map_err(|e| e.detail("operation", index))?;
                }
                Ok::<_, ApiError>(targets)
            })
            .map_err(|Cancelled| cancelled())??;
        self.targets = targets;
        self.deleted.extend(ops.iter().filter_map(|op| match op {
            Operation::Delete {
                target: Target::Id { entity_id },
            } => Some(entity_id.0),
            _ => None,
        }));
        self.added += ops
            .iter()
            .filter(|op| matches!(op, Operation::Add { .. }))
            .count();
        self.edits.extend(ops.into_iter().map(Held::Op));
        Ok(())
    }

    /// What the plugin keeps on the object, with its type: the last thing it
    /// asked to keep in this command, else what the drawing has.
    pub(super) fn ext_get(
        &self,
        ed: &Editor,
        owner: &str,
        target: Target,
    ) -> Result<Value, ApiError> {
        if let Target::Ref { client_ref } = &target {
            self.live(client_ref)?;
        }
        self.data.get(ed, owner, target, &self.alive())
    }

    /// Check a change to what the plugin keeps on an object, and hold it.
    pub(super) fn ext_set(
        &mut self,
        ed: &Editor,
        target: Target,
        change: ExtChange,
    ) -> Result<(), ApiError> {
        match &target {
            Target::Ref { client_ref } => self.live(client_ref)?,
            Target::Id { entity_id } => {
                let id = EntityId(entity_id.0);
                let there = ed
                    .read(move |doc| doc.contains(id))
                    .map_err(|Cancelled| cancelled())?;
                if !there {
                    return Err(ApiError::new(
                        ErrorCode::InvalidArguments,
                        "There is no object with that id in this drawing.",
                    ));
                }
            }
        }
        for list in change.refs.iter().flat_map(|refs| refs.values()) {
            self.can_refer(ed, list)?;
        }
        self.data.set(target, change)
    }

    /// Every one of `list` is an object the command can refer to.
    fn can_refer(&self, ed: &Editor, list: &[Target]) -> Result<(), ApiError> {
        let mut ids = Vec::new();
        for target in list {
            match target {
                Target::Ref { client_ref } => self.live(client_ref)?,
                Target::Id { entity_id } => ids.push(entity_id.0),
            }
        }
        let deleted = ids.iter().copied().find(|id| self.deleted.contains(id));
        let gone = match deleted {
            Some(id) => Some(id),
            None => ed
                .read(move |doc| ids.into_iter().find(|id| !doc.contains(EntityId(*id))))
                .map_err(|Cancelled| cancelled())?,
        };
        match gone {
            Some(id) => Err(ApiError::new(
                ErrorCode::InvalidReference,
                "A reference is to an object that is not in the drawing.",
            )
            .detail("entity_id", WireId(id))),
            None => Ok(()),
        }
    }

    fn alive(&self) -> Alive<'_> {
        Alive {
            targets: &self.targets,
            deleted: &self.deleted,
        }
    }

    /// A page of the objects carrying the plugin's data.
    pub(super) fn find(&self, ed: &Editor, owner: &str, wanted: Wanted) -> Result<Value, ApiError> {
        self.data.find(ed, owner, &self.alive(), wanted)
    }

    pub(super) fn drawing_get(&self, ed: &Editor, owner: &str) -> Result<Value, ApiError> {
        self.data.drawing_get(ed, owner)
    }

    pub(super) fn drawing_set(&mut self, value: Option<Value>) -> Result<(), ApiError> {
        self.data.drawing_set(value)
    }

    /// `client_ref` names an object this command added and has not deleted.
    fn live(&self, client_ref: &str) -> Result<(), ApiError> {
        if self.targets.is_live(client_ref) {
            return Ok(());
        }
        Err(ApiError::new(
            ErrorCode::InvalidReference,
            format!("client_ref {client_ref:?} is not an object this command added."),
        ))
    }
}

fn inserted(geometry: &NewGeometry) -> Option<&str> {
    match geometry {
        NewGeometry::Insert { block, .. } => Some(block.as_str()),
        _ => None,
    }
}

/// The plugin's own blocks read for the command, by name in lower case.
type OwnBlocks = HashMap<String, Arc<BlockDef>>;

/// An entity to add: a kind a plugin may add, that the drawing can build
/// (an insert of one of the plugin's own blocks, against that block).
fn check_new(doc: &Document, entity: &NewEntity, own: &OwnBlocks) -> Result<(), ApiError> {
    match &entity.geometry {
        NewGeometry::Hatch { .. } => {
            return Err(ApiError::new(
                ErrorCode::InvalidArguments,
                "A plugin cannot add hatches yet.",
            ))
        }
        NewGeometry::Insert {
            block,
            insertion,
            scale,
            rotation,
            values,
        } if doc.block_named(block).is_none() => {
            let def = own.get(&block.trim().to_lowercase()).ok_or_else(|| {
                ApiError::new(
                    ErrorCode::EntityNotFound,
                    format!("Neither the drawing nor the plugin has a block named {block:?}."),
                )
            })?;
            insert_of(def, insertion, *scale, *rotation, values)?;
        }
        _ => {
            entity_from_new(doc, &entity.geometry)?;
        }
    }
    if let Some(input) = &entity.attributes {
        attributes_from(doc, doc.new_object_attributes(), input)?;
    }
    Ok(())
}

/// One operation, against the drawing and the operations held before it. A
/// patch or replace of an object this command added is checked when it runs.
fn check_op(
    doc: &Document,
    targets: &mut Targets,
    op: &Operation,
    own: &OwnBlocks,
) -> Result<(), ApiError> {
    targets.check(doc, op)?;
    match op {
        Operation::Add { entity, .. } => check_new(doc, entity, own),
        Operation::Replace { target, entity } => {
            if let Target::Id { entity_id } = target {
                if let Some(object) = doc.object(EntityId(entity_id.0)) {
                    if !is_writable(&object.entity) {
                        return Err(loricad_api::convert::unsupported(&object.entity));
                    }
                }
            }
            check_new(doc, entity, own)
        }
        Operation::Patch { target, patch } => {
            if let (Target::Id { entity_id }, Some(geometry)) = (target, &patch.geometry) {
                if let Some(object) = doc.object(EntityId(entity_id.0)) {
                    if !is_writable(&object.entity) {
                        return Err(loricad_api::convert::unsupported(&object.entity));
                    }
                    patch_entity(doc, &object.entity, geometry)?;
                }
            }
            if let Some(input) = &patch.attributes {
                attributes_from(doc, doc.new_object_attributes(), input)?;
            }
            Ok(())
        }
        Operation::Delete { .. } => Ok(()),
    }
}

/// Where held changes go.
#[derive(Clone, Copy)]
pub(super) enum Into {
    /// An undo step of their own, with this name.
    Step(&'static str),
    /// The step with this token, which is being reviewed.
    Reviewed(u64),
}

/// Put everything held in the drawing, as one undo step or as part of the one
/// reviewed, and return the ids the plugin's names stand for. Nothing changes
/// if any of it fails.
pub(super) fn commit(
    ed: &Editor,
    to: Into,
    owner: &str,
    pending: Pending,
) -> Result<BTreeMap<String, WireId>, ApiError> {
    let Pending {
        edits,
        data,
        blocks,
        ..
    } = pending;
    if edits.is_empty() && data.is_empty() {
        return Ok(BTreeMap::new());
    }
    let maker = owner.to_owned();
    let in_mm = LayoutsInMm::of(ed);
    let run = move |tx: &mut Transaction| -> Result<HashMap<String, EntityId>, ApiError> {
        blocks.bring(tx)?;
        let mut added = HashMap::new();
        for held in &edits {
            match held {
                Held::Add(entity) => {
                    add_new_entity(tx, entity, &added, in_mm)?;
                }
                Held::Op(op) => run_operation(tx, op, &mut added, in_mm)?,
            }
        }
        data.apply(tx, &maker, &added)?;
        Ok(added)
    };
    let label = match to {
        Into::Step(label) => label,
        Into::Reviewed(token) => {
            return match ed
                .amend(token, owner, run)
                .map_err(|Cancelled| cancelled())?
            {
                Ok(added) => Ok(named(added)),
                Err(AmendError::Edit(error)) => Err(error),
                Err(AmendError::Moved) => Err(ApiError::new(
                    ErrorCode::StaleRevision,
                    "The drawing has been edited since, so nothing was changed.",
                )),
                Err(AmendError::Invalid(why)) => Err(ApiError::new(
                    ErrorCode::DocumentInvalid,
                    "That would leave the drawing invalid, so nothing was changed.",
                )
                .detail("reason", why)),
            }
        }
    };
    let why: Arc<Mutex<Option<ApiError>>> = Arc::default();
    let failed = Arc::clone(&why);
    let done = ed.transaction_by(label, Some(owner), move |tx| {
        run(tx).map_err(|error| {
            if let Ok(mut slot) = failed.lock() {
                *slot = Some(error);
            }
            Cancelled
        })
    });
    match done {
        Ok(added) => Ok(named(added)),
        Err(Cancelled) => Err(why
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .unwrap_or_else(|| {
                ApiError::new(
                    ErrorCode::OperationFailed,
                    "The edit was cancelled, or refused by another plugin; nothing was changed.",
                )
            })),
    }
}

/// The ids as the wire writes them, by the plugin's names.
fn named(added: HashMap<String, EntityId>) -> BTreeMap<String, WireId> {
    let ids = added.into_iter();
    ids.map(|(name, id)| (name, WireId(id.0))).collect()
}
