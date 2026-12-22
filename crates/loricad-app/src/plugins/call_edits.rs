//! What a plugin command asks to change, held until the plugin says it is
//! done: entities from `plugin.add`, the batch operations of `plugin.edit`
//! (add with a `client_ref`, patch, replace, delete) and the data it keeps on
//! objects. Each step is checked as it arrives, so a mistake is the plugin's to
//! hear about at once, and a step that fails changes nothing that is held.
//! [`commit`] then makes them all one undo step, in the order they were asked.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use loricad_api::convert::{attributes_from, entity_from_new, is_writable, patch_entity};
use loricad_api::ids::WireId;
use loricad_api::plugin_ops::{ENTITIES_MAX, EXT_SETS_MAX};
use loricad_api::write::{NewEntity, NewGeometry, Operation, Target};
use loricad_api::{ApiError, ErrorCode};
use loricad_commands::{Cancelled, Editor, SetExt};
use loricad_core::{Document, EntityId, EXT_VALUE_MAX};
use serde_json::{json, Value};

use crate::automation::{add_new_entity, resolve_target, run_operation, Targets};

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
    /// Extension data to keep (`Some`) or forget (`None`), in the order asked.
    sets: Vec<(Target, Option<String>)>,
    targets: Targets,
    added: usize,
}

impl Pending {
    /// How many entities the command adds.
    pub(super) fn added(&self) -> usize {
        self.added
    }

    /// Hold entities from `plugin.add`.
    pub(super) fn add(&mut self, ed: &Editor, list: Vec<NewEntity>) -> Result<(), ApiError> {
        if self.edits.len() + list.len() > ENTITIES_MAX {
            return Err(too_many());
        }
        let check = list.clone();
        ed.read(move |doc| check.iter().try_for_each(|e| check_new(doc, e)))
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
        let (check, mut targets) = (ops.clone(), self.targets.clone());
        let targets = ed
            .read(move |doc| {
                for (index, op) in check.iter().enumerate() {
                    check_op(doc, &mut targets, op).map_err(|e| e.detail("operation", index))?;
                }
                Ok::<_, ApiError>(targets)
            })
            .map_err(|Cancelled| cancelled())??;
        self.targets = targets;
        self.added += ops
            .iter()
            .filter(|op| matches!(op, Operation::Add { .. }))
            .count();
        self.edits.extend(ops.into_iter().map(Held::Op));
        Ok(())
    }

    /// What the plugin keeps on the object: the last thing it asked to keep in
    /// this command, else what the drawing has. `null` when there is none.
    pub(super) fn ext_get(
        &self,
        ed: &Editor,
        owner: &str,
        target: Target,
    ) -> Result<Value, ApiError> {
        let held = self.sets.iter().rev().find(|(t, _)| *t == target);
        let text = match (held, &target) {
            (Some((_, value)), _) => value.clone(),
            (None, Target::Ref { client_ref }) => {
                self.live(client_ref)?;
                None
            }
            (None, Target::Id { entity_id }) => {
                let (id, owner) = (EntityId(entity_id.0), owner.to_owned());
                ed.read(move |doc| doc.ext_get(id, &owner).map(str::to_owned))
                    .map_err(|Cancelled| cancelled())?
            }
        };
        let value = text
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .unwrap_or(Value::Null);
        Ok(json!({ "value": value }))
    }

    /// Check a change to what the plugin keeps on an object, and hold it.
    pub(super) fn ext_set(
        &mut self,
        ed: &Editor,
        target: Target,
        value: Option<Value>,
    ) -> Result<(), ApiError> {
        if self.sets.len() >= EXT_SETS_MAX {
            return Err(ApiError::new(
                ErrorCode::PayloadTooLarge,
                format!("A command may change the data of at most {EXT_SETS_MAX} objects."),
            ));
        }
        let text = match value {
            None | Some(Value::Null) => None,
            Some(value) => {
                let text = value.to_string();
                if text.len() > EXT_VALUE_MAX {
                    return Err(ApiError::new(
                        ErrorCode::PayloadTooLarge,
                        format!(
                            "What a plugin keeps on an object is at most {EXT_VALUE_MAX} bytes."
                        ),
                    ));
                }
                Some(text)
            }
        };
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
        self.sets.push((target, text));
        Ok(())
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

/// An entity to add: a kind a plugin may add, that the drawing can build.
fn check_new(doc: &Document, entity: &NewEntity) -> Result<(), ApiError> {
    if matches!(entity.geometry, NewGeometry::Hatch { .. }) {
        return Err(ApiError::new(
            ErrorCode::InvalidArguments,
            "A plugin cannot add hatches yet.",
        ));
    }
    entity_from_new(doc, &entity.geometry)?;
    if let Some(input) = &entity.attributes {
        attributes_from(doc, doc.new_object_attributes(), input)?;
    }
    Ok(())
}

/// One operation, against the drawing and the operations held before it. A
/// patch or replace of an object this command added is checked when it runs.
fn check_op(doc: &Document, targets: &mut Targets, op: &Operation) -> Result<(), ApiError> {
    targets.check(doc, op)?;
    match op {
        Operation::Add { entity, .. } => check_new(doc, entity),
        Operation::Replace { target, entity } => {
            if let Target::Id { entity_id } = target {
                if let Some(object) = doc.object(EntityId(entity_id.0)) {
                    if !is_writable(&object.entity) {
                        return Err(loricad_api::convert::unsupported(&object.entity));
                    }
                }
            }
            check_new(doc, entity)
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

/// Put everything held in the drawing as one undo step named `label`, and
/// return the ids the plugin's names stand for. Nothing changes if any of it
/// fails.
pub(super) fn commit(
    ed: &Editor,
    label: &'static str,
    owner: &str,
    pending: Pending,
) -> Result<BTreeMap<String, WireId>, ApiError> {
    let Pending { edits, sets, .. } = pending;
    if edits.is_empty() && sets.is_empty() {
        return Ok(BTreeMap::new());
    }
    let owner = owner.to_owned();
    let why: Arc<Mutex<Option<ApiError>>> = Arc::default();
    let failed = Arc::clone(&why);
    let done = ed.transaction(label, move |tx| {
        let run = || -> Result<HashMap<String, EntityId>, ApiError> {
            let mut added = HashMap::new();
            for held in &edits {
                match held {
                    Held::Add(entity) => {
                        add_new_entity(tx, entity, &added)?;
                    }
                    Held::Op(op) => run_operation(tx, op, &mut added)?,
                }
            }
            for (target, value) in sets {
                let id = resolve_target(&target, &added)?;
                // An object the command deleted after tagging keeps nothing.
                if tx.document().contains(id) {
                    tx.perform(SetExt::new(id, &owner, value));
                }
            }
            Ok(added)
        };
        run().map_err(|error| {
            if let Ok(mut slot) = failed.lock() {
                *slot = Some(error);
            }
            Cancelled
        })
    });
    match done {
        Ok(added) => Ok(added
            .into_iter()
            .map(|(name, id)| (name, WireId(id.0)))
            .collect()),
        Err(Cancelled) => Err(why
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
            .unwrap_or_else(|| {
                ApiError::new(
                    ErrorCode::OperationFailed,
                    "The entities could not be added; nothing was changed.",
                )
            })),
    }
}
