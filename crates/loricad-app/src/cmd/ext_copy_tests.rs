//! Plugin data and its references through every command that copies objects:
//! a pipe and its arrow, copied together, give pairs that refer to each other.

use loricad_canvas::{GripHit, Space};
use loricad_commands::{Cancelled, Editor, Reply};
use loricad_core::{Entity, EntityId, ExtEntry, Point};

use crate::array_cmd::array_rect;
use crate::array_edit::array_edit;
use crate::array_path::array_path;
use crate::modify::{copy_objects, mirror_objects};
use crate::scale_rotate::{rotate_objects, scale_objects};
use crate::state::AppState;

const PID: &str = "pid";

fn line(y: f64) -> Entity {
    Entity::Line {
        start: Point::new(0.0, y),
        end: Point::new(2.0, y),
    }
}

fn ids(state: &AppState) -> Vec<EntityId> {
    let objects = state.session().document().objects();
    objects.iter().map(|o| o.id).collect()
}

fn entry(state: &AppState, id: EntityId) -> ExtEntry {
    let doc = state.session().document();
    doc.ext_entry(id, PID).expect("has data").clone()
}

fn set(state: &mut AppState, id: EntityId, data: &str, refs: &[(&str, EntityId)]) {
    let entry = ExtEntry {
        data: data.into(),
        object_type: Some("t".into()),
        refs: (refs.iter())
            .map(|(name, id)| ((*name).to_owned(), vec![*id]))
            .collect(),
        ..ExtEntry::default()
    };
    state.perform(loricad_commands::SetExt::new(id, PID, Some(entry)));
}

/// A tag, then a pipe and an arrow, selected, that refer to each other; the
/// pipe also refers to the tag, which is not selected.
fn pipe() -> (AppState, [EntityId; 3]) {
    let mut state = AppState::new();
    for y in [50.0, 0.0, 1.0] {
        state.add_entity(line(y));
    }
    let [tag, pipe, arrow] = ids(&state)[..] else {
        panic!("three lines")
    };
    set(&mut state, pipe, "pipe", &[("arrow", arrow), ("tag", tag)]);
    set(&mut state, arrow, "arrow", &[("line", pipe)]);
    state.select_ids([pipe, arrow], false);
    (state, [tag, pipe, arrow])
}

fn run(
    state: &mut AppState,
    command: fn(&mut Editor) -> Result<(), Cancelled>,
    replies: Vec<Reply>,
) {
    state.start_command("Test", command);
    state.settle_command();
    for reply in replies {
        state.reply(reply);
        state.settle_command();
    }
    state.cancel_command();
}

fn typed(state: &mut AppState, command: fn(&mut Editor) -> Result<(), Cancelled>, inputs: &[&str]) {
    state.start_command("Test", command);
    state.settle_command();
    for input in inputs {
        state.cmd_submit(input);
        state.settle_command();
    }
    state.cancel_command();
}

/// The objects past the first three are pairs of a pipe and an arrow that
/// refer to each other, each pipe still to the one tag.
fn assert_pairs(state: &AppState, tag: EntityId, count: usize) {
    let all = ids(state);
    assert_eq!(all.len(), 3 + 2 * count);
    for pair in all[3..].chunks(2) {
        let (pipe, arrow) = (entry(state, pair[0]), entry(state, pair[1]));
        assert_eq!((&*pipe.data, &*arrow.data), ("pipe", "arrow"));
        assert_eq!(pipe.object_type.as_deref(), Some("t"));
        assert_eq!(pipe.refs["arrow"], [pair[1]]);
        assert_eq!(pipe.refs["tag"], [tag]);
        assert_eq!(arrow.refs["line"], [pair[0]]);
    }
}

#[test]
fn copy_mirror_rotate_and_scale_with_copy_give_pairs_and_undo_takes_the_data() {
    type Case = (
        fn(&mut Editor) -> Result<(), Cancelled>,
        &'static [&'static str],
    );
    let cases: [Case; 4] = [
        (copy_objects, &["0,0", "0,10"]),
        (mirror_objects, &["0,5", "1,5", "N"]),
        (rotate_objects, &["0,5", "C", "90"]),
        (scale_objects, &["0,5", "C", "2"]),
    ];
    for (command, inputs) in cases {
        let (mut state, [tag, ..]) = pipe();
        typed(&mut state, command, inputs);
        assert_pairs(&state, tag, 1);
        state.undo();
        assert_eq!(ids(&state).len(), 3);
        assert_eq!(state.session().document().ext_entries().len(), 2);
        state.redo();
        assert_pairs(&state, tag, 1);
    }
}

fn count(columns: f64) -> Vec<Reply> {
    vec![
        Reply::Keyword("COUnt".into()),
        Reply::Number(columns),
        Reply::Number(1.0),
        Reply::Enter,
    ]
}

#[test]
fn each_item_of_an_array_is_a_pair_and_keeps_its_own_data_when_it_is_edited() {
    let (mut state, [tag, ..]) = pipe();
    run(&mut state, array_rect, count(3.0));
    assert_pairs(&state, tag, 2);
    // The plugin renames one item; more columns leave that as it is.
    let item = ids(&state)[3];
    let arrow = ids(&state)[4];
    set(&mut state, item, "renamed", &[("arrow", arrow)]);
    state.start_command("ARRAYEDIT", array_edit);
    state.settle_command();
    state.answer_object(Point::default(), Some(item), false);
    state.settle_command();
    for reply in count(4.0) {
        state.reply(reply);
        state.settle_command();
    }
    let all = ids(&state);
    assert_eq!(all.len(), 9);
    let first = entry(&state, all[3]);
    assert_eq!(first.data, "renamed");
    assert_eq!(first.refs["arrow"], [all[4]]);
    assert_eq!(entry(&state, all[4]).refs["line"], [all[3]]);
    let new = entry(&state, all[7]);
    assert_eq!(new.data, "pipe", "a new item has the data of the source");
    assert_eq!(new.refs["arrow"], [all[8]]);
}

#[test]
fn an_array_that_follows_its_path_keeps_the_data_of_its_items() {
    let (mut state, [_, pipe, arrow]) = pipe();
    state.add_entity(Entity::Line {
        start: Point::new(0.0, -10.0),
        end: Point::new(100.0, -10.0),
    });
    let path = ids(&state)[3];
    state.select_ids([pipe, arrow], false);
    state.start_command("ARRAYPATH", array_path);
    state.settle_command();
    state.answer_object(Point::new(1.0, -10.0), Some(path), false);
    state.settle_command();
    state.reply(Reply::Enter);
    state.settle_command();
    let before = state.session().document().arrays()[0].items.clone();
    let mine = [("arrow", before[1])];
    set(&mut state, before[0], "mine", &mine);
    let longer = Entity::Line {
        start: Point::new(0.0, -10.0),
        end: Point::new(100.0, 10.0),
    };
    let change = vec![(path, longer)];
    state.perform(loricad_commands::ModifyEntities::new("Path", change));
    let after = state.session().document().arrays()[0].items.clone();
    assert_ne!(before[0], after[0], "laid out again");
    let first = entry(&state, after[0]);
    assert_eq!(first.data, "mine");
    assert_eq!(first.refs["arrow"], [after[1]]);
}

#[test]
fn a_grip_edit_with_copy_gives_pairs() {
    let (mut state, [tag, pipe, arrow]) = pipe();
    let hits = [pipe, arrow].map(|id| GripHit { id, index: 0 });
    state.start_grip_edit(hits.to_vec());
    state.settle_command();
    for input in ["C", "0,20", "X"] {
        state.cmd_submit(input);
        state.settle_command();
    }
    assert_pairs(&state, tag, 1);
}

#[test]
fn a_copied_layout_has_pairs_of_its_own() {
    let mut state = AppState::new();
    state.new_layout();
    let Space::Paper(layout) = state.space() else {
        panic!("a new layout is entered");
    };
    let old = ids(&state);
    state.add_entity(line(0.0));
    state.add_entity(line(1.0));
    let new: Vec<_> = ids(&state)
        .into_iter()
        .filter(|id| !old.contains(id))
        .collect();
    set(&mut state, new[0], "pipe", &[("arrow", new[1])]);
    set(&mut state, new[1], "arrow", &[("line", new[0])]);
    let before = ids(&state);
    state.duplicate_layout(layout, None);
    let mut copies = ids(&state);
    copies.retain(|id| {
        !before.contains(id) && state.session().document().ext_entry(*id, PID).is_some()
    });
    assert_eq!(copies.len(), 2);
    assert_eq!(entry(&state, copies[0]).refs["arrow"], [copies[1]]);
    assert_eq!(entry(&state, copies[1]).refs["line"], [copies[0]]);
}
