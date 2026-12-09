//! Library hatch patterns where a pattern is chosen (issue #324): HATCH's
//! `?` list, Recent fed by HATCH, HATCHEDIT and the Properties panel, and
//! the Properties panel's Pattern row.

use loricad_content::library::NameTaken;
use loricad_core::hatch::{HatchFill, PatternCatalog};
use loricad_core::{Entity, EntityId, Point};

use crate::hatch_cmd::hatch_objects;
use crate::hatch_edit::hatch_edit;
use crate::hatch_memory::FillChoice;
use crate::hatch_pattern_row::shared_name;
use crate::library_cmd_tests::app_with_library;
use crate::state::AppState;

const PAT: &str = "*BRICK, Brick wall\n0, 0,0, 0,6.35\n90, 0,0, 6.35,6.35, 6.35,-6.35\n";

/// A drawing with a library holding BRICK, and a square.
fn drawing(dir: &std::path::Path) -> AppState {
    let mut state = app_with_library(dir);
    let defs = PatternCatalog::parse(PAT).patterns;
    state
        .defaults()
        .library
        .with(|lib| lib.add_patterns(&defs, "Walls", true, NameTaken::Cancel, 0))
        .unwrap()
        .unwrap();
    state.add_entity(Entity::Rectangle {
        min: Point::new(0.0, 0.0),
        max: Point::new(100.0, 100.0),
    });
    state
}

fn recents(state: &AppState) -> Vec<String> {
    state
        .defaults()
        .library
        .with(|lib| lib.pattern_recents().to_vec())
        .unwrap()
}

/// Hatches the square with `pattern`, typed at HATCH's Pattern option.
fn hatch_with(state: &mut AppState, pattern: &str) -> EntityId {
    state.select_all();
    state.start_command("Hatch", hatch_objects);
    state.settle_command();
    state.answer_keyword("Pattern");
    state.settle_command();
    assert!(state.answer_typed(pattern));
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    state.click_select(None, false);
    the_hatch(state).0
}

fn the_hatch(state: &AppState) -> (EntityId, String) {
    state
        .session()
        .document()
        .objects()
        .iter()
        .find_map(|o| match &o.entity {
            Entity::Hatch(h) => match &h.fill {
                HatchFill::Pattern(p) => Some((o.id, p.name.to_uppercase())),
                _ => None,
            },
            _ => None,
        })
        .expect("a hatch")
}

#[test]
fn the_question_mark_lists_the_library_patterns_too() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut state = drawing(dir.path());
    state.select_all();
    state.start_command("Hatch", hatch_objects);
    state.settle_command();
    state.answer_keyword("Pattern");
    state.settle_command();
    assert!(state.answer_typed("?"));
    state.settle_command();
    let listed = state
        .cmdline
        .log
        .iter()
        .any(|l| l.contains("ANSI31") && l.contains("BRICK"));
    assert!(listed, "{:?}", state.cmdline.log);
}

#[test]
fn hatching_puts_the_pattern_first_in_recent() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut state = drawing(dir.path());
    hatch_with(&mut state, "brick");
    assert_eq!(the_hatch(&state).1, "BRICK");
    assert_eq!(recents(&state), ["brick"]);
    // SOLID and USER are not patterns of the tree.
    state
        .defaults()
        .hatch
        .change(|m| m.fill = FillChoice::Solid);
    state.select_all();
    state.start_command("Hatch", hatch_objects);
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    assert_eq!(recents(&state), ["brick"]);
}

#[test]
fn hatchedit_feeds_recent_only_when_the_pattern_changes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut state = drawing(dir.path());
    let id = hatch_with(&mut state, "ANSI31");
    assert_eq!(recents(&state), ["ansi31"]);
    let edit = |state: &mut AppState, answers: &[&str]| {
        state.select_ids([id], false);
        state.start_command("HatchEdit", hatch_edit);
        state.settle_command();
        for a in answers {
            state.answer_keyword(a);
            state.settle_command();
        }
        state.answer_enter();
        state.settle_command();
    };
    state
        .defaults()
        .library
        .with(|lib| lib.touch_recent_pattern("BRICK"))
        .unwrap()
        .unwrap();
    edit(&mut state, &["Style", "Ignore"]);
    assert_eq!(recents(&state), ["brick", "ansi31"], "same pattern");
    state.select_ids([id], false);
    state.start_command("HatchEdit", hatch_edit);
    state.settle_command();
    state.answer_keyword("Pattern");
    state.settle_command();
    assert!(state.answer_typed("ANSI37"));
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    assert_eq!(the_hatch(&state).1, "ANSI37");
    assert_eq!(recents(&state), ["ansi37", "brick", "ansi31"]);
}

#[test]
fn the_properties_panel_gives_the_hatches_a_library_pattern() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut state = drawing(dir.path());
    let id = hatch_with(&mut state, "ANSI31");
    let entity = state.session().document().get(id).cloned().unwrap();
    assert_eq!(shared_name(&[&entity]), Some(Some("ANSI31")));
    let rectangle = Entity::Rectangle {
        min: Point::new(0.0, 0.0),
        max: Point::new(1.0, 1.0),
    };
    assert_eq!(shared_name(&[&entity, &rectangle]), None);
    let before = match &entity {
        Entity::Hatch(h) => h.clone(),
        _ => unreachable!(),
    };
    state.select_ids([id], false);
    state.set_hatch_pattern("brick", None);
    let Some(Entity::Hatch(after)) = state.session().document().get(id).cloned() else {
        panic!("still a hatch");
    };
    let (HatchFill::Pattern(old), HatchFill::Pattern(new)) = (&before.fill, &after.fill) else {
        panic!("patterns");
    };
    assert_eq!(new.name.to_uppercase(), "BRICK");
    assert_eq!(new.scale_or_spacing, old.scale_or_spacing);
    assert_eq!(new.angle, old.angle);
    assert_eq!(new.origin, old.origin);
    assert_eq!(after.loops, before.loops);
    assert_eq!(recents(&state), ["brick", "ansi31"]);
    state.undo();
    assert_eq!(the_hatch(&state).1, "ANSI31", "one undo step");
}
