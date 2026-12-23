//! Extension data: text a plugin keeps on an object, under its own name, in
//! the drawing's file, with the plugin's name for the kind of object it is
//! (its *type*); and one entry a plugin keeps on the drawing itself. The core
//! never reads either; they are kept, saved and undone like the rest, and an
//! object's data goes with the object it belongs to.

use std::collections::{BTreeMap, BTreeSet};

use crate::{Document, EntityId, ExtRefs};

/// The most text one entry may hold, and the longest owner name.
pub const EXT_VALUE_MAX: usize = 64 * 1024;
pub const EXT_OWNER_MAX: usize = 64;
/// The longest type name.
pub const EXT_TYPE_MAX: usize = 64;

/// What one plugin keeps on one object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtEntry {
    /// The plugin's own text (JSON, by the plugin's choice).
    pub data: String,
    /// The plugin's name for what the object is (`"valve"`), if it gave one.
    pub object_type: Option<String>,
    /// The objects it refers to, in lists the plugin names (`ext_refs.rs`).
    pub refs: ExtRefs,
    /// The version of the plugin's data for this type that `data` was written
    /// in, counted from 1: an older plugin must not write over a newer one's.
    pub data_version: u32,
}

impl Default for ExtEntry {
    fn default() -> Self {
        Self {
            data: String::new(),
            object_type: None,
            refs: ExtRefs::new(),
            data_version: 1,
        }
    }
}

impl ExtEntry {
    /// Data with no type.
    pub fn untyped(data: impl Into<String>) -> Self {
        Self {
            data: data.into(),
            ..Self::default()
        }
    }
}

/// Whether `name` may be a type: 1 to [`EXT_TYPE_MAX`] ASCII letters, digits,
/// `_` or `-`, so that `"<plugin>:<type>"` can name it.
pub fn is_ext_type(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= EXT_TYPE_MAX
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExtTable {
    /// By object, then by the owner (a plugin's id).
    entries: BTreeMap<(EntityId, String), ExtEntry>,
    /// On the drawing, by owner.
    drawing: BTreeMap<String, String>,
    /// Entries whose object was edited without the owner looking at it.
    unreviewed: BTreeSet<(EntityId, String)>,
}

impl ExtTable {
    /// What each owner keeps on `id`, in the drawing or erased.
    pub(crate) fn on(&self, id: EntityId) -> impl Iterator<Item = (&str, &ExtEntry)> {
        self.entries
            .range((id, String::new())..)
            .take_while(move |((of, _), _)| *of == id)
            .map(|((_, owner), entry)| (owner.as_str(), entry))
    }
}

impl Document {
    /// What `owner` keeps on `id`, if the object is still in the drawing.
    pub fn ext_get(&self, id: EntityId, owner: &str) -> Option<&str> {
        self.ext_entry(id, owner).map(|e| e.data.as_str())
    }

    /// The whole entry `owner` keeps on `id`, type included.
    pub fn ext_entry(&self, id: EntityId, owner: &str) -> Option<&ExtEntry> {
        if !self.contains(id) {
            return None;
        }
        self.ext.entries.get(&(id, owner.to_owned()))
    }

    /// Keep `entry` (or nothing) for `owner` on `id`; returns what was there.
    /// An object that is not in the drawing keeps nothing.
    pub fn set_ext(
        &mut self,
        id: EntityId,
        owner: &str,
        entry: Option<ExtEntry>,
    ) -> Option<ExtEntry> {
        let key = (id, owner.to_owned());
        match entry {
            Some(entry) if self.contains(id) => self.ext.entries.insert(key, entry),
            Some(_) => None,
            None => self.ext.entries.remove(&key),
        }
    }

    /// Every entry on an object still in the drawing, in order, for saving.
    pub fn ext_entries(&self) -> Vec<(EntityId, &str, &ExtEntry)> {
        self.ext
            .entries
            .iter()
            .filter(|((id, _), _)| self.contains(*id))
            .map(|((id, owner), entry)| (*id, owner.as_str(), entry))
            .collect()
    }

    /// The entries `owner` keeps on objects still in the drawing, in id order.
    pub fn ext_entries_of<'a>(
        &'a self,
        owner: &'a str,
    ) -> impl Iterator<Item = (EntityId, &'a ExtEntry)> + 'a {
        self.ext
            .entries
            .iter()
            .filter(move |((id, by), _)| by == owner && self.contains(*id))
            .map(|((id, _), entry)| (*id, entry))
    }

    /// Whether any object has extension data.
    pub fn has_ext(&self) -> bool {
        !self.ext.entries.is_empty()
    }

    /// Note that the object of `owner`'s entry on `id` was edited without the
    /// owner reviewing the edit. Says whether that is news. The mark is no
    /// part of the undo history: undoing leaves it, which only makes the
    /// owner look once too often.
    pub fn mark_unreviewed(&mut self, id: EntityId, owner: &str) -> bool {
        self.ext_entry(id, owner).is_some() && self.ext.unreviewed.insert((id, owner.to_owned()))
    }

    /// The owner has seen to its entry on `id`.
    pub fn clear_unreviewed(&mut self, id: EntityId, owner: &str) {
        self.ext.unreviewed.remove(&(id, owner.to_owned()));
    }

    /// Whether `owner`'s entry on `id` carries that mark.
    pub fn is_unreviewed(&self, id: EntityId, owner: &str) -> bool {
        !self.ext.unreviewed.is_empty()
            && self.ext_entry(id, owner).is_some()
            && self.ext.unreviewed.contains(&(id, owner.to_owned()))
    }

    /// What each owner keeps on `id`, in the drawing or erased.
    pub fn ext_on(&self, id: EntityId) -> impl Iterator<Item = (&str, &ExtEntry)> {
        self.ext.on(id)
    }

    /// What `owner` keeps on the drawing.
    pub fn drawing_ext(&self, owner: &str) -> Option<&str> {
        self.ext.drawing.get(owner).map(String::as_str)
    }

    /// Keep `value` (or nothing) for `owner` on the drawing; returns what was
    /// there.
    pub fn set_drawing_ext(&mut self, owner: &str, value: Option<String>) -> Option<String> {
        match value {
            Some(value) => self.ext.drawing.insert(owner.to_owned(), value),
            None => self.ext.drawing.remove(owner),
        }
    }

    /// Every entry on the drawing, by owner, for saving.
    pub fn drawing_ext_entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.ext
            .drawing
            .iter()
            .map(|(owner, value)| (owner.as_str(), value.as_str()))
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

    fn text(data: &str) -> Option<ExtEntry> {
        Some(ExtEntry::untyped(data))
    }

    #[test]
    fn data_is_kept_per_owner_and_only_for_objects_in_the_drawing() {
        let mut doc = Document::default();
        let id = doc.add(line());
        assert_eq!(doc.set_ext(id, "a", text("1")), None);
        assert_eq!(doc.set_ext(id, "b", text("2")), None);
        assert_eq!(doc.set_ext(id, "a", text("3")), text("1"));
        assert_eq!(doc.ext_get(id, "a"), Some("3"));
        assert_eq!(doc.ext_get(id, "b"), Some("2"));
        assert_eq!(doc.ext_get(id, "c"), None);
        assert_eq!(doc.set_ext(id, "a", None), text("3"));
        assert_eq!(doc.ext_get(id, "a"), None);
        // Nothing is kept for an id that is not there.
        assert_eq!(doc.set_ext(EntityId(999), "a", text("x")), None);
        assert_eq!(doc.ext_entries().len(), 1);
    }

    #[test]
    fn data_goes_when_its_object_does() {
        let mut doc = Document::default();
        let id = doc.add(line());
        doc.set_ext(id, "a", text("1"));
        doc.remove(id);
        assert_eq!(doc.ext_get(id, "a"), None);
        assert!(doc.ext_entries().is_empty());
        assert_eq!(doc.ext_entries_of("a").count(), 0);
    }

    #[test]
    fn the_type_is_kept_beside_the_data_and_listed_by_owner() {
        let mut doc = Document::default();
        let (a, b) = (doc.add(line()), doc.add(line()));
        let valve = ExtEntry {
            data: "{}".into(),
            object_type: Some("valve".into()),
            ..ExtEntry::default()
        };
        doc.set_ext(b, "pid", Some(valve.clone()));
        doc.set_ext(a, "pid", text("1"));
        doc.set_ext(a, "other", text("2"));
        assert_eq!(doc.ext_entry(b, "pid"), Some(&valve));
        let pid: Vec<_> = doc.ext_entries_of("pid").map(|(id, _)| id).collect();
        assert_eq!(pid, vec![a, b]);
    }

    #[test]
    fn drawing_data_is_one_entry_per_owner() {
        let mut doc = Document::default();
        assert_eq!(doc.set_drawing_ext("pid", Some("1".into())), None);
        assert_eq!(
            doc.set_drawing_ext("pid", Some("2".into())),
            Some("1".into())
        );
        doc.set_drawing_ext("other", Some("x".into()));
        assert_eq!(doc.drawing_ext("pid"), Some("2"));
        let owners: Vec<_> = doc.drawing_ext_entries().map(|(o, _)| o).collect();
        assert_eq!(owners, vec!["other", "pid"]);
        assert_eq!(doc.set_drawing_ext("pid", None), Some("2".into()));
        assert_eq!(doc.drawing_ext("pid"), None);
    }

    #[test]
    fn type_names_are_short_plain_words() {
        assert!(is_ext_type("valve"));
        assert!(is_ext_type("process_line-2"));
        for bad in [
            "",
            "pid:valve",
            "a b",
            "vålve",
            &"x".repeat(EXT_TYPE_MAX + 1),
        ] {
            assert!(!is_ext_type(bad), "{bad}");
        }
    }
}
