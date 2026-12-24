//! `entities.apply_batch`: add, patch, replace and delete entities as one
//! undo step. Everything that can be checked without editing is checked
//! first; the edits then run in a checked transaction that validates the
//! whole drawing before recording and reverts if it is not valid.

use std::collections::{BTreeMap, HashMap};
use std::mem::discriminant;

use loricad_api::convert::{
    attributes_from, entity_from_new, is_writable, patch_entity, unsupported,
};
use loricad_api::limits::{BATCH_OPERATIONS_MAX, POINTS_PER_BATCH_MAX};
use loricad_api::ops::SpaceFilter;
use loricad_api::write::{
    BatchArgs, BatchResult, ChangesDto, NewEntity, NewGeometry, Operation, Target,
};
use loricad_api::{ApiError, ErrorCode, WireId};
use loricad_commands::{
    AddCopies, Changes, CheckedError, ModifyAttributes, ModifyEntities, Provenance,
};
use loricad_core::{Document, Entity, EntityId, InsertUnits, LayoutId};

use super::document_id;
use super::guard::{open_for_change, Caller};
use super::hatch_mutate;
use super::mutate_parse::parse_batch;
use crate::space_unit::LayoutsInMm;
use crate::state::AppState;

fn refuse(code: ErrorCode, message: impl Into<String>) -> ApiError {
    ApiError::new(code, message)
}

/// What each operation will touch, worked out before the first edit.
fn check_shape(args: &BatchArgs) -> Result<(), ApiError> {
    if args.operations.len() > BATCH_OPERATIONS_MAX {
        return Err(refuse(
            ErrorCode::PayloadTooLarge,
            format!("A batch can have at most {BATCH_OPERATIONS_MAX} operations."),
        )
        .detail("limit", BATCH_OPERATIONS_MAX));
    }
    let mut points = 0usize;
    for op in &args.operations {
        if let Operation::Add { entity, .. } | Operation::Replace { entity, .. } = op {
            if let loricad_api::write::NewGeometry::Polyline { points: p, .. } = &entity.geometry {
                points += p.len();
            }
        }
    }
    if points > POINTS_PER_BATCH_MAX {
        return Err(refuse(
            ErrorCode::PayloadTooLarge,
            format!("A batch can have at most {POINTS_PER_BATCH_MAX} polyline points."),
        )
        .detail("limit", POINTS_PER_BATCH_MAX));
    }
    Ok(())
}

/// A hatch that follows `id` would be left without its boundary if the
/// object turned into another kind.
fn followed_by_hatch(document: &Document, id: EntityId) -> bool {
    document.objects().iter().any(|o| match &o.entity {
        Entity::Hatch(h) => h.associative && h.source_ids().any(|s| s == id),
        _ => false,
    })
}

fn layout_of(
    document: &Document,
    space: &Option<SpaceFilter>,
) -> Result<Option<LayoutId>, ApiError> {
    match space {
        None => Ok(document.active_layout()),
        Some(SpaceFilter::Model) => Ok(None),
        Some(SpaceFilter::Paper { layout_id }) => {
            let id = LayoutId(layout_id.0);
            document.layout(id).map(|_| Some(id)).ok_or_else(|| {
                refuse(ErrorCode::InvalidReference, "No such layout.")
                    .detail("layout_id", layout_id)
            })
        }
    }
}

pub(crate) fn resolve(
    target: &Target,
    added: &HashMap<String, EntityId>,
) -> Result<EntityId, ApiError> {
    match target {
        Target::Id { entity_id } => Ok(EntityId(entity_id.0)),
        Target::Ref { client_ref } => added
            .get(client_ref)
            .copied()
            .ok_or_else(|| refuse(ErrorCode::InvalidReference, "Unknown client_ref.")),
    }
}

/// The entity `geometry` describes, for `layout` (model space for `None`). A
/// block in other units than that space's is scaled by their ratio on top of
/// the scale given, as INSERT does.
fn build(
    document: &Document,
    geometry: &NewGeometry,
    layout: Option<LayoutId>,
    in_mm: LayoutsInMm,
) -> Result<Entity, ApiError> {
    let mut entity = entity_from_new(document, geometry)?;
    if let Entity::Insert(insert) = &mut entity {
        let ratio = InsertUnits::ratio(insert.block.unit, in_mm.unit_in(document, layout));
        insert.scale_x *= ratio;
        insert.scale_y *= ratio;
        if !insert.scale_x.is_normal() {
            return Err(refuse(
                ErrorCode::InvalidArguments,
                "The scale is not usable once the block's units are converted to the drawing's.",
            ));
        }
    }
    Ok(entity)
}

pub(crate) fn add(
    tx: &mut loricad_commands::Transaction,
    entity: &NewEntity,
    added: &HashMap<String, EntityId>,
    in_mm: LayoutsInMm,
) -> Result<EntityId, ApiError> {
    let document = tx.document();
    let layout = layout_of(document, &entity.space)?;
    let built = match &entity.geometry {
        NewGeometry::Hatch {
            boundary,
            pattern,
            associative,
        } => hatch_mutate::build(document, boundary, pattern, *associative, added)?,
        geometry => build(document, geometry, layout, in_mm)?,
    };
    let base = document.new_object_attributes();
    let attrs = match &entity.attributes {
        Some(input) => attributes_from(document, base, input)?,
        None => base,
    };
    tx.perform(AddCopies::new("Add", vec![(built, attrs)]).in_layout(layout));
    tx.document()
        .objects()
        .last()
        .map(|o| o.id)
        .ok_or_else(|| refuse(ErrorCode::InternalError, "The new entity vanished."))
}

pub(crate) fn run_operation(
    tx: &mut loricad_commands::Transaction,
    op: &Operation,
    added: &mut HashMap<String, EntityId>,
    in_mm: LayoutsInMm,
) -> Result<(), ApiError> {
    match op {
        Operation::Add { client_ref, entity } => {
            let id = add(tx, entity, added, in_mm)?;
            added.insert(client_ref.clone(), id);
        }
        Operation::Patch { target, patch } => {
            let id = resolve(target, added)?;
            let Some(object) = tx.document().object(id) else {
                return Err(refuse(ErrorCode::EntityNotFound, "No such entity."));
            };
            let (old, old_attrs) = (object.entity.clone(), object.attrs.clone());
            // Layer, colour and the like are the same on every kind; only a
            // change of shape needs a kind the API can build.
            if patch.geometry.is_some() && !loricad_api::insert_new::is_patchable(&old) {
                return Err(unsupported(&old));
            }
            if let Some(geometry) = &patch.geometry {
                let new = patch_entity(tx.document(), &old, geometry)?;
                if new != old {
                    tx.perform(ModifyEntities::new("Modify", vec![(id, new)]));
                }
            }
            set_attributes(tx, id, old_attrs, patch.attributes.as_ref())?;
        }
        Operation::Replace { target, entity } => {
            let id = resolve(target, added)?;
            let Some(object) = tx.document().object(id) else {
                return Err(refuse(ErrorCode::EntityNotFound, "No such entity."));
            };
            let (old, old_attrs) = (object.entity.clone(), object.attrs.clone());
            let layout = object.layout;
            if !is_writable(&old) {
                return Err(unsupported(&old));
            }
            let new = build(tx.document(), &entity.geometry, layout, in_mm)?;
            if discriminant(&new) != discriminant(&old) && followed_by_hatch(tx.document(), id) {
                return Err(refuse(
                    ErrorCode::InvalidReference,
                    "An associative hatch follows this entity, so its kind cannot change.",
                )
                .detail("entity_id", WireId(id.0)));
            }
            if new != old {
                tx.perform(ModifyEntities::new("Modify", vec![(id, new)]));
            }
            set_attributes(tx, id, old_attrs, entity.attributes.as_ref())?;
        }
        Operation::Delete { target } => {
            let id = resolve(target, added)?;
            tx.remove(vec![id]);
        }
    }
    Ok(())
}

fn set_attributes(
    tx: &mut loricad_commands::Transaction,
    id: EntityId,
    old: loricad_core::Attributes,
    input: Option<&loricad_api::write::AttributesInput>,
) -> Result<(), ApiError> {
    let Some(input) = input else {
        return Ok(());
    };
    let new = attributes_from(tx.document(), old.clone(), input)?;
    if new != old {
        tx.perform(ModifyAttributes::new("Modify", vec![(id, new)]));
    }
    Ok(())
}

pub(super) fn changes_dto(c: &Changes) -> ChangesDto {
    let ids = |v: &[EntityId]| v.iter().map(|id| WireId(id.0)).collect();
    ChangesDto {
        added: ids(&c.added),
        removed: ids(&c.removed),
        changed: ids(&c.changed),
        layers: c.layers,
        units: c.units,
        dim_style: c.dim_style,
        layouts: c.layouts,
        blocks: c.blocks,
        linetypes: c.linetypes,
    }
}

/// A name for the undo step: printable, short.
pub(super) fn step_name(label: Option<&str>) -> String {
    let clean: String = label
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    if clean.trim().is_empty() {
        "Automation edit".to_owned()
    } else {
        clean.trim().to_owned()
    }
}

pub fn apply_batch(
    state: &mut AppState,
    instance: &str,
    caller: &Caller,
    arguments: serde_json::Value,
) -> Result<serde_json::Value, ApiError> {
    let args: BatchArgs = parse_batch(arguments)?;
    check_shape(&args)?;
    let in_mm = LayoutsInMm(state.settings.layouts_in_mm);
    run_edit(
        state,
        instance,
        caller,
        Edit {
            document_id: &args.document_id,
            expected_revision: args.expected_revision.0,
            label: args.label.as_deref(),
        },
        |document| super::batch_targets::check_all(document, &args.operations),
        |tx| {
            let mut added = HashMap::new();
            for (index, op) in args.operations.iter().enumerate() {
                run_operation(tx, op, &mut added, in_mm)
                    .map_err(|e| e.detail("operation", index))?;
            }
            Ok(added)
        },
    )
}

/// Which drawing an edit is for, the revision the caller saw, and the name
/// of the undo step.
pub(super) struct Edit<'a> {
    pub document_id: &'a str,
    pub expected_revision: u64,
    pub label: Option<&'a str>,
}

/// An edit made as one checked, undoable step by the caller: the drawing is
/// found and its revision checked, `check` looks at it before anything
/// changes, `edit` makes the changes (and returns the names it gave new
/// entities), and the result says what changed. A refusal at any point
/// leaves the drawing as it was.
pub(super) fn run_edit(
    state: &mut AppState,
    instance: &str,
    caller: &Caller,
    edit: Edit<'_>,
    check: impl FnOnce(&Document) -> Result<(), ApiError>,
    make: impl FnOnce(&mut loricad_commands::Transaction) -> Result<HashMap<String, EntityId>, ApiError>,
) -> Result<serde_json::Value, ApiError> {
    let index = open_for_change(
        state,
        instance,
        edit.document_id,
        Some(edit.expected_revision),
    )?;
    let doc = &mut state.docs[index];
    let uid = doc.uid;
    let before = doc.session.revision();
    check(doc.session.document())?;

    let name = step_name(edit.label);
    let outcome =
        doc.session
            .checked_transaction(&name, Provenance::Automation(caller.grant_id), make);
    let (added, changes) = match outcome {
        Ok(done) => done,
        Err(CheckedError::Edit(error)) => return Err(error),
        Err(CheckedError::Invalid(why)) => {
            return Err(refuse(
                ErrorCode::DocumentInvalid,
                "The edit would leave the drawing invalid, so nothing was changed.",
            )
            .detail("reason", why));
        }
    };
    doc.prune_selection();
    let after = doc.session.revision();
    let ids: BTreeMap<String, WireId> = added
        .into_iter()
        .map(|(reference, id)| (reference, WireId(id.0)))
        .collect();
    let result = BatchResult {
        document_id: document_id(instance, uid),
        revision_before: WireId(before),
        revision_after: WireId(after),
        changed: after != before,
        history_step: (after != before).then_some(name),
        history_token: (after != before)
            .then(|| doc.session.history().top_undo().map(|s| WireId(s.token)))
            .flatten(),
        ids,
        changes: changes_dto(&changes),
    };
    serde_json::to_value(&result)
        .map_err(|_| refuse(ErrorCode::InternalError, "The result could not be encoded."))
}
