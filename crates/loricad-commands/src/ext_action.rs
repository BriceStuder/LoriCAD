//! Undoable extension data: on an object, and on the drawing.

use loricad_core::{Document, EntityId, ExtEntry};

use crate::{Action, Changes};

pub struct SetExt {
    id: EntityId,
    owner: String,
    /// What to put there on `apply`; after it, what was there before.
    entry: Option<ExtEntry>,
}

impl SetExt {
    pub fn new(id: EntityId, owner: &str, entry: Option<ExtEntry>) -> Self {
        Self {
            id,
            owner: owner.to_owned(),
            entry,
        }
    }
}

impl Action for SetExt {
    fn name(&self) -> String {
        "Extension data".to_owned()
    }

    fn apply(&mut self, doc: &mut Document) {
        self.entry = doc.set_ext(self.id, &self.owner, self.entry.take());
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

/// What a plugin keeps on the drawing itself.
pub struct SetDrawingExt {
    owner: String,
    /// What to put there on `apply`; after it, what was there before.
    value: Option<String>,
}

impl SetDrawingExt {
    pub fn new(owner: &str, value: Option<String>) -> Self {
        Self {
            owner: owner.to_owned(),
            value,
        }
    }
}

impl Action for SetDrawingExt {
    fn name(&self) -> String {
        "Drawing data".to_owned()
    }

    fn apply(&mut self, doc: &mut Document) {
        self.value = doc.set_drawing_ext(&self.owner, self.value.take());
    }

    fn revert(&mut self, doc: &mut Document) {
        self.apply(doc);
    }

    fn changes(&self) -> Changes {
        Changes {
            plugin_data: true,
            ..Changes::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_data_is_undone_and_redone() {
        let mut doc = Document::default();
        doc.set_drawing_ext("pid", Some("1".into()));
        let mut action = SetDrawingExt::new("pid", Some("2".into()));
        action.apply(&mut doc);
        assert_eq!(doc.drawing_ext("pid"), Some("2"));
        action.revert(&mut doc);
        assert_eq!(doc.drawing_ext("pid"), Some("1"));
        action.apply(&mut doc);
        assert_eq!(doc.drawing_ext("pid"), Some("2"));
        assert!(!action.changes().is_empty());
        assert!(!action.changes().dirty().all);
    }
}
