//! Which objects the operations of an edit name, checked one operation at a
//! time against the drawing and the operations before it: an MCP batch checks
//! its whole list before the first edit, and a plugin command checks each step
//! as the plugin sends it.

use std::collections::HashSet;

use loricad_api::write::{NewGeometry, Operation, Target};
use loricad_api::{ApiError, ErrorCode};
use loricad_core::{Document, EntityId};

fn refuse(code: ErrorCode, message: impl Into<String>) -> ApiError {
    ApiError::new(code, message)
}

/// The names given so far, the existing objects already named, and the names
/// whose object an earlier operation deleted.
#[derive(Clone, Debug, Default)]
pub(crate) struct Targets {
    refs: HashSet<String>,
    touched: HashSet<u64>,
    gone: HashSet<String>,
}

impl Targets {
    /// Whether `client_ref` names an object added earlier and not deleted.
    pub(crate) fn is_live(&self, client_ref: &str) -> bool {
        self.refs.contains(client_ref) && !self.gone.contains(client_ref)
    }

    /// Check `op` and remember what it names.
    pub(crate) fn check(&mut self, document: &Document, op: &Operation) -> Result<(), ApiError> {
        let target = match op {
            Operation::Add { client_ref, entity } => {
                if client_ref.is_empty() || client_ref.len() > 64 {
                    return Err(refuse(
                        ErrorCode::InvalidArguments,
                        "client_ref must be 1 to 64 characters.",
                    ));
                }
                if let NewGeometry::Hatch { boundary, .. } = &entity.geometry {
                    for target in boundary {
                        match target {
                            Target::Id { entity_id }
                                if document.object(EntityId(entity_id.0)).is_none() =>
                            {
                                return Err(refuse(
                                    ErrorCode::EntityNotFound,
                                    "A boundary entity is not there.",
                                )
                                .detail("entity_id", entity_id));
                            }
                            Target::Ref { client_ref: named } if !self.is_live(named) => {
                                return Err(refuse(
                                    ErrorCode::InvalidReference,
                                    format!(
                                        "client_ref {named:?} is not added earlier in this batch."
                                    ),
                                ));
                            }
                            _ => {}
                        }
                    }
                }
                if !self.refs.insert(client_ref.clone()) {
                    return Err(refuse(
                        ErrorCode::InvalidArguments,
                        format!("client_ref {client_ref:?} is used twice."),
                    ));
                }
                return Ok(());
            }
            Operation::Patch { target, .. }
            | Operation::Replace { target, .. }
            | Operation::Delete { target } => target,
        };
        match target {
            Target::Id { entity_id } => {
                if document.object(EntityId(entity_id.0)).is_none() {
                    return Err(refuse(ErrorCode::EntityNotFound, "No such entity.")
                        .detail("entity_id", entity_id));
                }
                if !self.touched.insert(entity_id.0) {
                    return Err(refuse(
                        ErrorCode::InvalidArguments,
                        "An existing entity can be the target of only one operation per batch.",
                    )
                    .detail("entity_id", entity_id));
                }
            }
            Target::Ref { client_ref } => {
                if !self.refs.contains(client_ref.as_str()) {
                    return Err(refuse(
                        ErrorCode::InvalidReference,
                        format!("client_ref {client_ref:?} is not added earlier in this batch."),
                    ));
                }
                if self.gone.contains(client_ref.as_str()) {
                    return Err(refuse(
                        ErrorCode::InvalidReference,
                        format!("{client_ref:?} was deleted earlier in this batch."),
                    ));
                }
                if matches!(op, Operation::Delete { .. }) {
                    self.gone.insert(client_ref.clone());
                }
            }
        }
        Ok(())
    }
}

/// Check a whole list, naming the operation that fails.
pub(super) fn check_all(document: &Document, ops: &[Operation]) -> Result<(), ApiError> {
    let mut targets = Targets::default();
    for (index, op) in ops.iter().enumerate() {
        targets
            .check(document, op)
            .map_err(|e| e.detail("operation", index))?;
    }
    Ok(())
}
