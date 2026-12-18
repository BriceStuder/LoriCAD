//! Editing the source objects of an array: ARRAYEDIT's Source option hides
//! the copies and leaves the sources to be changed with any command, and
//! ARRAYCLOSE then saves the changes (the array is laid out again from the
//! changed sources) or discards them (the sources go back as they were).
//! Hiding is the isolation of `isolate.rs`: it is not an undo step and is not
//! saved with the drawing.

use std::sync::{Arc, Mutex, PoisonError};

use loricad_commands::{Cancelled, Editor, Options};
use loricad_core::array_layout::layout;
use loricad_core::{ArrayRecord, Entity, EntityId, Point};
use loricad_ui::key;

use crate::array_cmd::{fits, make, read_source};
use crate::defaults::EditorDefaults;

/// The array whose source objects are being edited, kept with what commands
/// remember (`CommandDefaults`) so that every command sees it.
#[derive(Clone, Default)]
pub(crate) struct SourceEditing(Arc<Mutex<Option<Editing>>>);

struct Editing {
    array: u64,
    /// Where the array is arrayed from, which is kept however the sources
    /// are changed.
    anchor: Point,
    /// The sources as they were, to go back to.
    snapshot: Vec<(EntityId, Entity)>,
    /// The copies hidden for the time.
    hidden: Vec<EntityId>,
}

impl SourceEditing {
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<Editing>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The id of the array being edited, if one is.
    #[cfg(test)]
    pub(crate) fn array(&self) -> Option<u64> {
        self.slot().as_ref().map(|e| e.array)
    }
}

/// Start editing the source objects of `record`: hide its copies and select
/// the sources.
pub(crate) fn begin(ed: &Editor, record: &ArrayRecord) -> Result<(), Cancelled> {
    let defaults = ed.defaults();
    let state = &defaults.array_source;
    if state.slot().is_some() {
        ed.say(key!(
            "The source objects of an array are being edited: use ARRAYCLOSE first."
        ));
        return Ok(());
    }
    let sources = record.sources.clone();
    let found = ed.read({
        let (record, sources) = (record.clone(), sources.clone());
        move |doc| {
            let anchor = doc.array_anchor(&record)?;
            let snapshot: Vec<_> = (sources.iter())
                .filter_map(|id| Some((*id, doc.get(*id)?.clone())))
                .collect();
            Some((anchor, snapshot, doc.hidden_objects().to_vec()))
        }
    })?;
    let Some((anchor, snapshot, mut hidden)) = found else {
        ed.say(key!("The source objects of the array are gone."));
        return Ok(());
    };
    let copies = record.items.clone();
    hidden.extend(copies.iter().copied());
    ed.set_hidden_objects(hidden)?;
    ed.select(sources);
    *state.slot() = Some(Editing {
        array: record.id,
        anchor,
        snapshot,
        hidden: copies,
    });
    ed.say(key!(
        "Change the source objects, then use ARRAYCLOSE to save or discard the changes."
    ));
    Ok(())
}

/// ARRAYCLOSE: end the editing of an array's source objects.
pub fn array_close(ed: &mut Editor) -> Result<(), Cancelled> {
    let defaults = ed.defaults();
    let state = &defaults.array_source;
    if state.slot().is_none() {
        ed.say(key!("No array is being edited."));
        return Ok(());
    }
    let save = ed.get_keyword(
        Options::new(key!("Save changes to the array or discard them?"))
            .keyword("Save", "S")
            .keyword("Discard", "D")
            .default("Save".to_owned()),
    )? == "Save";
    let Some(editing) = state.slot().take() else {
        return Ok(());
    };
    // The copies are shown again, the ones that are left.
    let shown = editing.hidden.clone();
    let hidden = ed.read(move |doc| {
        let mut hidden = doc.hidden_objects().to_vec();
        hidden.retain(|id| !shown.contains(id));
        hidden
    })?;
    ed.set_hidden_objects(hidden)?;
    if save {
        save_changes(ed, &editing)
    } else {
        let back = editing.snapshot;
        ed.transaction("Discard array source changes", move |tx| {
            for (id, entity) in &back {
                if tx.document().object(*id).is_some() {
                    tx.modify(*id, |_| entity.clone());
                }
            }
            Ok(())
        })
    }
}

/// Lay the array out again from its sources as they are now.
fn save_changes(ed: &mut Editor, editing: &Editing) -> Result<(), Cancelled> {
    let id = editing.array;
    let found = ed.read(move |doc| {
        let record = doc.arrays().iter().find(|a| a.id == id)?.clone();
        let curve = doc.array_curve(&record);
        Some((record, curve))
    })?;
    let Some((mut record, curve)) = found else {
        ed.say(key!("The source objects of the array are gone."));
        return Ok(());
    };
    record.base = Some(editing.anchor);
    let Some(source) = read_source(ed, record.sources.clone())? else {
        ed.say(key!("The source objects of the array are gone."));
        return Ok(());
    };
    let shape = record.shape;
    let Some(items) = layout(&shape, editing.anchor, curve.as_ref()) else {
        ed.say(key!("The array cannot be laid out there."));
        return Ok(());
    };
    if !fits(ed, &source, items.len()) {
        return Ok(());
    }
    make(ed, source, items, shape, Some(record))
}

#[cfg(test)]
mod tests {
    use loricad_commands::{ModifyEntities, Reply};
    use loricad_core::Entity;

    use super::*;
    use crate::array_cmd::array_rect;
    use crate::array_edit::array_edit;
    use crate::state::AppState;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn square(size: f64) -> Entity {
        Entity::Rectangle {
            min: p(0.0, 0.0),
            max: p(size, size),
        }
    }

    fn reply(state: &mut AppState, replies: &[Reply]) {
        for r in replies {
            state.reply(r.clone());
            state.settle_command();
        }
    }

    /// A 2 by 2 square arrayed 3 across and 2 up, with ARRAYEDIT's Source
    /// option taken on it.
    fn editing() -> AppState {
        let mut state = AppState::new();
        state.add_entity(square(2.0));
        state.select_all();
        state.start_command("ARRAYRECT", array_rect);
        state.settle_command();
        let keys = [
            Reply::Keyword("COUnt".into()),
            Reply::Number(3.0),
            Reply::Number(2.0),
            Reply::Keyword("Spacing".into()),
            Reply::Number(5.0),
            Reply::Number(5.0),
            Reply::Enter,
        ];
        reply(&mut state, &keys);
        let item = state.session().document().arrays()[0].items[0];
        state.start_command("ARRAYEDIT", array_edit);
        state.settle_command();
        state.answer_object(p(0.0, 0.0), Some(item), false);
        state.settle_command();
        reply(&mut state, &[Reply::Keyword("SOUrce".into())]);
        state
    }

    fn change_source(state: &mut AppState, size: f64) {
        let source = state.session().document().arrays()[0].sources[0];
        state.perform(ModifyEntities::new("Change", vec![(source, square(size))]));
    }

    fn widths(state: &AppState) -> Vec<f64> {
        let doc = state.session().document();
        doc.objects()
            .iter()
            .filter_map(|o| match o.entity {
                Entity::Rectangle { min, max } => Some(max.x - min.x),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn editing_the_source_hides_the_copies_and_saving_lays_them_out_again() {
        let mut state = editing();
        let doc = state.session().document();
        assert_eq!(
            state.defaults().array_source.array(),
            Some(doc.arrays()[0].id)
        );
        assert_eq!(doc.hidden_objects().len(), 5, "the copies");
        assert_eq!(state.selection().len(), 1, "the source");
        change_source(&mut state, 4.0);
        state.start_command("ARRAYCLOSE", array_close);
        state.settle_command();
        reply(&mut state, &[Reply::Keyword("Save".into())]);
        let doc = state.session().document();
        assert!(doc.hidden_objects().is_empty());
        assert_eq!(state.defaults().array_source.array(), None);
        assert_eq!(widths(&state), [4.0; 6], "every item has the new size");
        assert_eq!(doc.arrays()[0].items.len(), 5);
    }

    #[test]
    fn discarding_puts_the_source_back_and_leaves_the_copies() {
        let mut state = editing();
        change_source(&mut state, 4.0);
        state.start_command("ARRAYCLOSE", array_close);
        state.settle_command();
        reply(&mut state, &[Reply::Keyword("Discard".into())]);
        assert!(state.session().document().hidden_objects().is_empty());
        assert_eq!(widths(&state), [2.0; 6]);
    }

    #[test]
    fn closing_with_no_edit_under_way_says_so() {
        let mut state = AppState::new();
        state.start_command("ARRAYCLOSE", array_close);
        state.settle_command();
        assert!(state
            .cmdline
            .log
            .iter()
            .any(|l| l.contains("No array is being edited")));
    }
}
