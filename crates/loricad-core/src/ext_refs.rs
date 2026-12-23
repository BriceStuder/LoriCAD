//! References between objects in plugin data, and what copying does to it.
//!
//! Beside its opaque data an entry may hold named lists of object ids
//! (`"arrows": [12, 13]`). A plugin declares them and the app keeps them, as
//! AutoCAD keeps an XRECORD's pointer codes: ids inside the data itself are
//! never touched, so a plugin that wants its links to survive a copy puts
//! them here.
//!
//! A copied object gets all of the original's data. A reference to an object
//! copied with it points at that copy; any other keeps the original within
//! one drawing, and is dropped on the way to another. A reference to an
//! erased object stays in the entry, so that undoing the erase brings it back,
//! but is not shown ([`Document::live_refs`]) or saved.

use std::collections::{BTreeMap, HashMap};

use crate::{Document, EntityId, ExtEntry};

/// Named lists of the objects an entry refers to.
pub type ExtRefs = BTreeMap<String, Vec<EntityId>>;

/// The most objects one entry may refer to, in all its lists.
pub const EXT_REFS_MAX: usize = 1_000;
/// The most lists one entry may have.
pub const EXT_REF_LISTS_MAX: usize = 32;

/// Data given to an object, by the plugin that keeps it.
pub type ExtCopy = (EntityId, String, ExtEntry);

impl ExtEntry {
    /// This entry with its references kept where `to` answers, and pointing
    /// at what it answers. A list left empty is left out.
    fn with_refs_through(&self, to: impl Fn(EntityId) -> Option<EntityId>) -> ExtEntry {
        let refs = self
            .refs
            .iter()
            .map(|(name, ids)| {
                let ids: Vec<EntityId> = ids.iter().filter_map(|id| to(*id)).collect();
                (name.clone(), ids)
            })
            .filter(|(_, ids)| !ids.is_empty())
            .collect();
        ExtEntry {
            data: self.data.clone(),
            object_type: self.object_type.clone(),
            refs,
            data_version: self.data_version,
        }
    }
}

impl Document {
    /// The references of `entry` whose objects are in the drawing.
    pub fn live_refs(&self, entry: &ExtEntry) -> ExtRefs {
        entry
            .with_refs_through(|id| self.contains(id).then_some(id))
            .refs
    }

    /// The data the copies in `pairs` (original, copy), made together, get
    /// from their originals in this drawing. An original may just have been
    /// erased, as the items of an array are when it is laid out again.
    pub fn ext_for_copies(&self, pairs: &[(EntityId, EntityId)]) -> Vec<ExtCopy> {
        self.ext_copied(pairs, Some)
    }

    /// As [`Document::ext_for_copies`], for copies in another drawing, where
    /// an id of this one means nothing.
    pub(crate) fn ext_for_transplants(&self, pairs: &[(EntityId, EntityId)]) -> Vec<ExtCopy> {
        self.ext_copied(pairs, |_| None)
    }

    fn ext_copied(
        &self,
        pairs: &[(EntityId, EntityId)],
        not_copied: impl Fn(EntityId) -> Option<EntityId>,
    ) -> Vec<ExtCopy> {
        if !self.has_ext() {
            return Vec::new();
        }
        let copies: HashMap<EntityId, EntityId> = pairs.iter().copied().collect();
        let to = |id| copies.get(&id).copied().or_else(|| not_copied(id));
        pairs
            .iter()
            .flat_map(|(from, copy)| {
                self.ext
                    .on(*from)
                    .map(|(owner, entry)| (*copy, owner.to_owned(), entry.with_refs_through(to)))
            })
            .collect()
    }

    /// Give objects the data in `copies`.
    pub fn put_ext(&mut self, copies: &[ExtCopy]) {
        for (id, owner, entry) in copies {
            self.set_ext(*id, owner, Some(entry.clone()));
        }
    }

    /// Take back what [`Document::put_ext`] did to objects that had none.
    pub fn take_ext(&mut self, copies: &[ExtCopy]) {
        for (id, owner, _) in copies {
            self.set_ext(*id, owner, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entity, Placement, Point};

    fn line() -> Entity {
        Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
        }
    }

    fn entry(data: &str, refs: &[(&str, &[EntityId])]) -> ExtEntry {
        ExtEntry {
            data: data.into(),
            object_type: Some("t".into()),
            refs: refs
                .iter()
                .map(|(name, ids)| ((*name).to_owned(), ids.to_vec()))
                .collect(),
            data_version: 2,
        }
    }

    /// A pipe with an arrow and a tag: the pipe refers to both, and each of
    /// them to the pipe.
    fn pipe() -> (Document, [EntityId; 3]) {
        let mut doc = Document::default();
        let [pipe, arrow, tag] = [line(), line(), line()].map(|e| doc.add(e));
        let of_pipe = entry("pipe", &[("arrows", &[arrow]), ("tag", &[tag])]);
        doc.set_ext(pipe, "pid", Some(of_pipe));
        doc.set_ext(arrow, "pid", Some(entry("arrow", &[("line", &[pipe])])));
        doc.set_ext(tag, "pid", Some(entry("tag", &[("line", &[pipe])])));
        (doc, [pipe, arrow, tag])
    }

    #[test]
    fn copies_made_together_refer_to_each_other_and_otherwise_to_the_original() {
        let (mut doc, [pipe, arrow, tag]) = pipe();
        let (pipe2, arrow2) = (doc.add(line()), doc.add(line()));
        let copies = doc.ext_for_copies(&[(pipe, pipe2), (arrow, arrow2)]);
        doc.put_ext(&copies);
        // The tag was not copied, so the copy refers to the original's.
        let expected = entry("pipe", &[("arrows", &[arrow2]), ("tag", &[tag])]);
        assert_eq!(doc.ext_entry(pipe2, "pid"), Some(&expected));
        let expected = entry("arrow", &[("line", &[pipe2])]);
        assert_eq!(doc.ext_entry(arrow2, "pid"), Some(&expected));
        // The original is as it was.
        let refs = &doc.ext_entry(pipe, "pid").unwrap().refs;
        assert_eq!(refs["arrows"], [arrow]);
        doc.take_ext(&copies);
        assert_eq!(doc.ext_entry(pipe2, "pid"), None);
    }

    #[test]
    fn a_reference_to_an_erased_object_is_not_shown_and_comes_back_with_it() {
        let (mut doc, [pipe, arrow, tag]) = pipe();
        let removed = doc.remove_many(&[arrow]);
        let of_pipe = doc.ext_entry(pipe, "pid").unwrap().clone();
        let live = doc.live_refs(&of_pipe);
        assert_eq!(live.keys().collect::<Vec<_>>(), ["tag"]);
        assert_eq!(live["tag"], [tag]);
        doc.insert_many(removed);
        assert_eq!(doc.live_refs(&of_pipe), of_pipe.refs);
    }

    #[test]
    fn a_paste_in_another_drawing_drops_references_to_what_stayed_behind() {
        let (src, [pipe, arrow, _]) = pipe();
        let mut dst = Document::default();
        // So that the ids differ, and those of the source name other objects.
        for _ in 0..5 {
            dst.add(line());
        }
        let place = Placement::Loose { dx: 1.0, dy: 0.0 };
        let clip = src.extract(&[pipe, arrow]);
        let before = dst.clone();
        let done = dst.absorb(&clip, &place, None);
        let ids = done.ids();
        let of_pipe = dst.ext_entry(ids[0], "pid").unwrap();
        assert_eq!(*of_pipe, entry("pipe", &[("arrows", &[ids[1]])]));
        let of_arrow = dst.ext_entry(ids[1], "pid").unwrap();
        assert_eq!(*of_arrow, entry("arrow", &[("line", &[ids[0]])]));
        let after = dst.clone();
        dst.unabsorb(&done);
        assert_eq!(dst.ext, before.ext);
        dst.reabsorb(&done);
        assert_eq!(dst, after);
    }

    #[test]
    fn a_paste_in_the_drawing_copied_from_keeps_them() {
        let (mut doc, [pipe, arrow, tag]) = pipe();
        let clip = doc.extract(&[pipe, arrow]);
        let place = Placement::Loose { dx: 1.0, dy: 0.0 };
        let ids = doc.absorb_own(&clip, &place, None).ids();
        let expected = entry("pipe", &[("arrows", &[ids[1]]), ("tag", &[tag])]);
        assert_eq!(doc.ext_entry(ids[0], "pid"), Some(&expected));
    }

    #[test]
    fn a_paste_as_a_block_carries_no_data() {
        let (src, [pipe, ..]) = pipe();
        let mut dst = Document::default();
        let place = Placement::Block {
            name: "B".into(),
            base: Point::default(),
            at: Point::default(),
        };
        dst.absorb(&src.extract(&[pipe]), &place, None);
        assert!(!dst.has_ext());
    }
}
