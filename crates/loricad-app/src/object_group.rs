//! What the Properties panel's selector narrows the selection to: the objects
//! of one kind, or those a plugin made of one type ("Valve"), whatever kind
//! they are underneath. The panel's edits then go to those alone.

use loricad_core::{Document, EntityKind, Object};

use crate::plugins::Catalogue;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Of a type an installed plugin declares: `"<plugin>:<type>"`.
    Type(&'static str),
    /// Of a kind, and of no such type.
    Kind(EntityKind),
}

impl From<EntityKind> for Group {
    fn from(kind: EntityKind) -> Self {
        Group::Kind(kind)
    }
}

impl Group {
    pub fn of(catalogue: &Catalogue, document: &Document, object: &Object) -> Self {
        match catalogue.of(document, object.id) {
            Some(kind) => Group::Type(kind.id),
            None => Group::Kind(object.entity.kind()),
        }
    }
}

/// Whether an edit narrowed to `group` (`None` for everything) goes to `object`.
pub fn takes(
    group: Option<Group>,
    catalogue: &Catalogue,
    document: &Document,
    object: &Object,
) -> bool {
    group.is_none_or(|g| g == Group::of(catalogue, document, object))
}
