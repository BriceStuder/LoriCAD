//! Undoable extension data on an object.

use loricad_core::{Document, EntityId};

use crate::{Action, Changes};

pub struct SetExt {
    id: EntityId,
    owner: String,
    /// What to put there on `apply`; after it, what was there before.
    value: Option<String>,
}

impl SetExt {
    pub fn new(id: EntityId, owner: &str, value: Option<String>) -> Self {
        Self {
            id,
            owner: owner.to_owned(),
            value,
        }
    }
}

impl Action for SetExt {
    fn name(&self) -> String {
        "Extension data".to_owned()
    }

    fn apply(&mut self, doc: &mut Document) {
        self.value = doc.set_ext(self.id, &self.owner, self.value.take());
    }

    fn revert(&mut self, doc: &mut Document) {
        self.apply(doc);
    }

    /// Reported as the object having changed, which is true of what a plugin
    /// knows about it, and keeps the history from treating the edit as empty.
    fn changes(&self) -> Changes {
        Changes {
            changed: vec![self.id],
            ..Changes::default()
        }
    }
}
