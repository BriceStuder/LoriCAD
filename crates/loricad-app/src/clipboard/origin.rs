//! Which drawing something was copied from, so that a paste back into it can
//! tell its object ids still mean the same objects.

use super::copy_picked;
use crate::state::AppState;

impl AppState {
    /// Names the active drawing while it is open. `None` in the Block Editor,
    /// whose objects are numbered on their own.
    pub(super) fn drawing_key(&self) -> Option<u64> {
        let doc = &self.docs[self.active];
        doc.block_edit.is_none().then_some(doc.uid)
    }

    /// COPYCLIP, and with a base point asked for, COPYBASE.
    pub(super) fn start_copy(&mut self, name: &str, with_base: bool) {
        let (slot, from) = (self.clipboard.clone(), self.drawing_key());
        self.start_command(name, move |ed| copy_picked(ed, slot, from, with_base));
    }

    #[cfg(test)]
    pub(crate) fn paste_to_original(&mut self) {
        self.paste_clipboard(super::Paste::Original);
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Entity, EntityId, ExtEntry, Point};

    use super::super::Paste;
    use super::*;

    fn line(state: &mut AppState) -> EntityId {
        state.add_entity(Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(2.0, 0.0),
        });
        let objects = state.session().document().objects();
        objects.last().expect("just added").id
    }

    fn set(state: &mut AppState, id: EntityId, refs: &[(&str, EntityId)]) {
        let entry = ExtEntry {
            refs: (refs.iter())
                .map(|(name, id)| ((*name).to_owned(), vec![*id]))
                .collect(),
            ..ExtEntry::untyped("{}")
        };
        state.perform(loricad_commands::SetExt::new(id, "pid", Some(entry)));
    }

    /// The last two objects, and the references the first of them has.
    fn pasted(state: &AppState) -> (EntityId, EntityId, loricad_core::ExtRefs) {
        let doc = state.session().document();
        let [.., pipe, arrow] = doc.objects() else {
            panic!("two objects")
        };
        let back = &doc.ext_entry(arrow.id, "pid").expect("data").refs;
        assert_eq!(back["line"], [pipe.id]);
        let refs = doc.ext_entry(pipe.id, "pid").expect("data").refs.clone();
        (pipe.id, arrow.id, refs)
    }

    #[test]
    fn a_paste_keeps_references_to_what_stayed_behind_only_in_the_same_drawing() {
        let mut state = AppState::new();
        let (tag, pipe, arrow) = (line(&mut state), line(&mut state), line(&mut state));
        set(&mut state, pipe, &[("arrow", arrow), ("tag", tag)]);
        set(&mut state, arrow, &[("line", pipe)]);
        assert!(state.copy_to_clipboard(&[pipe, arrow], None));

        // Where it was, and at a point asked for on a command's thread.
        for how in [Paste::Original, Paste::At] {
            state.paste_clipboard(how);
            state.settle_command();
            if how == Paste::At {
                state.answer_point(Point::new(0.0, 9.0));
                state.settle_command();
            }
            let (new, new_arrow, refs) = pasted(&state);
            assert_ne!(new, pipe);
            assert_eq!(refs["arrow"], [new_arrow]);
            assert_eq!(refs["tag"], [tag]);
        }

        // Another drawing, whose own objects have the ids of the first's.
        state.new_document();
        for _ in 0..4 {
            line(&mut state);
        }
        state.paste_clipboard(Paste::Original);
        let (_, new_arrow, refs) = pasted(&state);
        assert_eq!(refs["arrow"], [new_arrow]);
        assert_eq!(refs.get("tag"), None, "the tag stayed behind");
    }
}
