//! Undoable extension data: on an object, and on the drawing.

use loricad_core::{Document, EntityId, ExtCopy, ExtEntry};

use crate::{Action, Changes};

pub struct SetExt {
    id: EntityId,
    owner: String,
    /// What to put there on `apply`; after it, what was there before.
    entry: Option<ExtEntry>,
    /// The user changed it, not the plugin whose it is.
    by_user: bool,
}

impl SetExt {
    pub fn new(id: EntityId, owner: &str, entry: Option<ExtEntry>) -> Self {
        Self {
            id,
            owner: owner.to_owned(),
            entry,
            by_user: false,
        }
    }

    /// The user changed the plugin's data (in the Properties panel): the
    /// plugin has yet to hear of it, and has seen to nothing.
    pub fn by_user(id: EntityId, owner: &str, entry: ExtEntry) -> Self {
        Self {
            by_user: true,
            ..Self::new(id, owner, Some(entry))
        }
    }
}

impl Action for SetExt {
    fn name(&self) -> String {
        "Extension data".to_owned()
    }

    fn apply(&mut self, doc: &mut Document) {
        self.revert(doc);
        // A plugin that writes the entry has seen to its object.
        if !self.by_user {
            doc.clear_unreviewed(self.id, &self.owner);
        }
    }

    fn revert(&mut self, doc: &mut Document) {
        self.entry = doc.set_ext(self.id, &self.owner, self.entry.take());
    }

    /// Reported as the object having changed, which is true of what a plugin
    /// knows about it, and keeps the history from treating the edit as empty.
    fn changes(&self) -> Changes {
        Changes {
            changed: vec![self.id],
            ..Changes::default()
        }
    }

    fn data_changed(&self) -> Vec<(EntityId, String)> {
        let mine = self.by_user.then(|| (self.id, self.owner.clone()));
        mine.into_iter().collect()
    }
}

/// Give copies, already in the drawing, the plugin data of their originals.
/// Each run of pairs (original, copy) was copied together, so references
/// among its objects go to its copies (see `loricad_core::ExtRefs`).
pub struct CopyExt {
    runs: Vec<Vec<(EntityId, EntityId)>>,
    /// Worked out the first time the action runs.
    copies: Option<Vec<ExtCopy>>,
}

impl CopyExt {
    pub fn new(runs: Vec<Vec<(EntityId, EntityId)>>) -> Self {
        Self { runs, copies: None }
    }
}

impl Action for CopyExt {
    fn name(&self) -> String {
        "Extension data".to_owned()
    }

    fn apply(&mut self, doc: &mut Document) {
        let runs = &self.runs;
        let copies = (self.copies).get_or_insert_with(|| {
            runs.iter()
                .flat_map(|run| doc.ext_for_copies(run))
                .collect()
        });
        doc.put_ext(copies);
    }

    fn revert(&mut self, doc: &mut Document) {
        if let Some(copies) = &self.copies {
            doc.take_ext(copies);
        }
    }

    fn changes(&self) -> Changes {
        Changes {
            plugin_data: true,
            ..Changes::default()
        }
    }

    fn copied(&self) -> Vec<(Option<EntityId>, EntityId)> {
        let pairs = self.runs.iter().flatten();
        pairs.map(|(from, copy)| (Some(*from), *copy)).collect()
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
