//! Extension data: text a plugin keeps on an object, under its own name, in
//! the drawing's file. The core never reads it; it is kept, saved and undone
//! like the rest, and it goes with the object it belongs to.

use std::collections::BTreeMap;

use crate::{Document, EntityId};

/// The most text one entry may hold, and the longest owner name.
pub const EXT_VALUE_MAX: usize = 64 * 1024;
pub const EXT_OWNER_MAX: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExtTable {
    /// By object, then by the owner (a plugin's id).
    entries: BTreeMap<(EntityId, String), String>,
}

impl Document {
    /// What `owner` keeps on `id`, if the object is still in the drawing.
    pub fn ext_get(&self, id: EntityId, owner: &str) -> Option<&str> {
        if !self.contains(id) {
            return None;
        }
        self.ext
            .entries
            .get(&(id, owner.to_owned()))
            .map(String::as_str)
    }

    /// Keep `value` (or nothing) for `owner` on `id`; returns what was there.
    /// An object that is not in the drawing keeps nothing.
    pub fn set_ext(&mut self, id: EntityId, owner: &str, value: Option<String>) -> Option<String> {
        let key = (id, owner.to_owned());
        match value {
            Some(value) if self.contains(id) => self.ext.entries.insert(key, value),
            Some(_) => None,
            None => self.ext.entries.remove(&key),
        }
    }

    /// Every entry on an object still in the drawing, in order, for saving.
    pub fn ext_entries(&self) -> Vec<(EntityId, &str, &str)> {
        self.ext
            .entries
            .iter()
            .filter(|((id, _), _)| self.contains(*id))
            .map(|((id, owner), value)| (*id, owner.as_str(), value.as_str()))
            .collect()
    }

    /// Whether any object has extension data.
    pub fn has_ext(&self) -> bool {
        !self.ext.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entity, Point};

    fn line() -> Entity {
        Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
        }
    }

    #[test]
    fn data_is_kept_per_owner_and_only_for_objects_in_the_drawing() {
        let mut doc = Document::default();
        let id = doc.add(line());
        assert_eq!(doc.set_ext(id, "a", Some("1".into())), None);
        assert_eq!(doc.set_ext(id, "b", Some("2".into())), None);
        assert_eq!(doc.set_ext(id, "a", Some("3".into())), Some("1".into()));
        assert_eq!(doc.ext_get(id, "a"), Some("3"));
        assert_eq!(doc.ext_get(id, "b"), Some("2"));
        assert_eq!(doc.ext_get(id, "c"), None);
        assert_eq!(doc.set_ext(id, "a", None), Some("3".into()));
        assert_eq!(doc.ext_get(id, "a"), None);
        // Nothing is kept for an id that is not there.
        assert_eq!(doc.set_ext(EntityId(999), "a", Some("x".into())), None);
        assert_eq!(doc.ext_entries().len(), 1);
    }

    #[test]
    fn data_goes_when_its_object_does() {
        let mut doc = Document::default();
        let id = doc.add(line());
        doc.set_ext(id, "a", Some("1".into()));
        doc.remove(id);
        assert_eq!(doc.ext_get(id, "a"), None);
        assert!(doc.ext_entries().is_empty());
    }
}
