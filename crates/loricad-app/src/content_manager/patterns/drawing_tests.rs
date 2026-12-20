//! This drawing's patterns (issue #324): which are listed, adding them to
//! the library (a taken name asks), and hatching with the drawing's lines.

use loricad_content::library::NameTaken;
use loricad_core::hatch::{
    builtin, HatchBoundary, HatchEntity, HatchFill, HatchLoop, HatchLoopFlags, HatchPattern,
    HatchPolyline, PatternCatalog, PatternDef, PatternType,
};
use loricad_core::{Ccs, Entity, Point};

use super::super::super::import::ImportTaken;
use super::super::super::tests::{apply, frame};
use super::super::super::{Place, Request, View, Window};
use super::super::{Chosen, PatternAction, PatternPlace};
use super::{items, selected_pattern_names, used_pattern, Kin};
use crate::content_manager::actions::Action;
use crate::hatch_memory::{pattern_def, FillChoice, Memory};
use crate::library_cmd_tests::app_with_library;
use crate::state::AppState;

const LIBRARY: &str = "*BRICK, Brick wall\n0, 0,0, 0,6.35\n90, 0,0, 6.35,6.35, 6.35,-6.35\n";
/// Another BRICK (wider courses), and a pattern the library does not have.
const DRAWN: &str = "*BRICK\n0, 0,0, 0,10\n90, 0,0, 10,10, 10,-10\n\n*MYPAT\n30, 0,0, 0,4, 2,-1\n";

fn act(a: PatternAction) -> Vec<Action> {
    vec![Action::Pattern(a)]
}

fn square() -> HatchLoop {
    let p = Point::new;
    HatchLoop {
        flags: HatchLoopFlags(HatchLoopFlags::EXTERNAL | HatchLoopFlags::POLYLINE),
        boundary: HatchBoundary::Polyline(HatchPolyline {
            vertices: vec![p(0.0, 0.0), p(50.0, 0.0), p(50.0, 50.0), p(0.0, 50.0)],
            bulges: Vec::new(),
            closed: true,
        }),
        sources: Vec::new(),
    }
}

fn hatch(def: &PatternDef, metric: bool, scale: f64) -> Entity {
    let pattern = HatchPattern::from_definition(
        &def.for_drawing(metric),
        PatternType::Predefined,
        scale,
        0.3,
        Point::new(5.0, 5.0),
    )
    .expect("pattern");
    Entity::Hatch(Box::new(HatchEntity::new(
        vec![square()],
        HatchFill::Pattern(pattern),
    )))
}

/// A library holding BRICK, and a drawing hatched with ANSI31 twice, its
/// own BRICK, MYPAT, a solid fill and user-defined lines.
fn drawing(dir: &std::path::Path) -> AppState {
    let mut state = app_with_library(dir);
    let defs = PatternCatalog::parse(LIBRARY).patterns;
    state
        .defaults()
        .library
        .with(|lib| lib.add_patterns(&defs, "", true, NameTaken::Cancel, 0))
        .unwrap()
        .unwrap();
    let metric = state.session().document().units().metric();
    let ansi31 = builtin().find("ANSI31").expect("built in").clone();
    let drawn = PatternCatalog::parse(DRAWN).patterns;
    let mut entities = vec![hatch(&ansi31, metric, 1.0), hatch(&ansi31, metric, 3.0)];
    entities.extend(drawn.iter().map(|d| hatch(d, metric, 2.0)));
    entities.push(Entity::Hatch(Box::new(HatchEntity::new(
        vec![square()],
        HatchFill::Solid,
    ))));
    let user = HatchPattern::user_defined(2.0, 0.0, true, Point::default()).expect("user");
    entities.push(Entity::Hatch(Box::new(HatchEntity::new(
        vec![square()],
        HatchFill::Pattern(user),
    ))));
    for entity in entities {
        state.add_entity(entity);
    }
    state
}

fn library_names(state: &AppState) -> Vec<String> {
    let mut names: Vec<String> = state
        .defaults()
        .library
        .with(|lib| lib.patterns().iter().map(|p| p.name().to_owned()).collect())
        .unwrap();
    names.sort();
    names
}

#[test]
fn this_drawing_lists_the_patterns_its_hatches_use() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = drawing(dir.path());
    let found = state
        .defaults()
        .library
        .with(|lib| items(state.session().document(), Some(lib)))
        .unwrap();
    let listed: Vec<(String, usize, Kin)> = found
        .iter()
        .map(|i| {
            let drawn = i.drawn.expect("drawn");
            (i.def.name.clone(), drawn.uses, drawn.kin)
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("ANSI31".to_owned(), 2, Kin::BuiltIn { same: true }),
            ("BRICK".to_owned(), 1, Kin::Library { same: false }),
            ("MYPAT".to_owned(), 1, Kin::New),
        ]
    );
    // The built-in pattern's description comes with it.
    assert!(!found[0].def.description.is_empty());

    let mut win = Window::default();
    win.open_on(Place::Patterns(PatternPlace::Drawing));
    for view in [View::Grid, View::List] {
        win.view = view;
        apply(
            &mut win,
            &state,
            act(PatternAction::Choose(Some(Chosen::Drawing("BRICK".into())))),
        );
        frame(&mut win, &state);
    }
}

#[test]
fn a_pattern_of_the_drawing_is_added_and_a_taken_name_asks() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = drawing(dir.path());
    let mut win = Window::default();
    win.open_on(Place::Patterns(PatternPlace::Drawing));
    let add = |name: &str, how| act(PatternAction::AddFromDrawing(name.into(), how));

    apply(&mut win, &state, add("MYPAT", None));
    assert_eq!(library_names(&state), ["BRICK", "MYPAT"]);
    assert!(win.status.contains("MYPAT"), "{}", win.status);

    // Built in with the same lines: nothing to add, nothing asked.
    apply(&mut win, &state, add("ANSI31", None));
    assert!(win.patterns.waiting.is_empty());
    assert_eq!(library_names(&state), ["BRICK", "MYPAT"]);

    // The library's BRICK has other lines: the user is asked.
    apply(&mut win, &state, add("BRICK", None));
    assert_eq!(win.patterns.waiting, [("BRICK".to_owned(), false)]);
    frame(&mut win, &state);
    apply(&mut win, &state, add("BRICK", Some(ImportTaken::KeepBoth)));
    assert!(win.patterns.waiting.is_empty());
    assert_eq!(library_names(&state), ["BRICK", "BRICK_2", "MYPAT"]);
    let kept = pattern_def(&state.defaults().library, "BRICK_2").expect("added");
    let ours = used_pattern(state.session().document(), "BRICK").unwrap();
    assert!(kept.same_lines(&ours));

    // Replacing: the library's BRICK now draws the drawing's lines.
    apply(&mut win, &state, add("BRICK", None));
    apply(&mut win, &state, add("BRICK", Some(ImportTaken::Replace)));
    let replaced = pattern_def(&state.defaults().library, "BRICK").expect("there");
    assert!(replaced.same_lines(&ours));

    // In the library now with the same lines: nothing is asked.
    apply(&mut win, &state, add("MYPAT", None));
    assert!(win.patterns.waiting.is_empty(), "same lines: nothing asked");
}

#[test]
fn several_patterns_are_added_together_and_only_a_taken_name_asks() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = drawing(dir.path());
    let mut win = Window::default();
    win.open_on(Place::Patterns(PatternPlace::Drawing));
    let names = ["ANSI31", "BRICK", "MYPAT"].map(str::to_owned).to_vec();
    let add = PatternAction::AddAllFromDrawing(names);
    apply(&mut win, &state, act(add));
    assert_eq!(library_names(&state), ["BRICK", "MYPAT"]);
    assert_eq!(win.patterns.waiting, [("BRICK".to_owned(), false)]);
    assert!(win.status.contains("MYPAT"), "{}", win.status);
}

#[test]
fn a_built_in_name_with_other_lines_is_kept_under_a_new_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut state = app_with_library(dir.path());
    let metric = state.session().document().units().metric();
    let mut odd = builtin().find("ANSI31").expect("built in").clone();
    odd.lines[0].delta.1 *= 3.0;
    state.add_entity(hatch(&odd, metric, 1.0));
    let mut win = Window::default();
    win.open_on(Place::Patterns(PatternPlace::Drawing));
    let add = |how| act(PatternAction::AddFromDrawing("ANSI31".into(), how));
    apply(&mut win, &state, add(None));
    assert_eq!(win.patterns.waiting, [("ANSI31".to_owned(), true)]);
    apply(&mut win, &state, act(PatternAction::DropWaiting));
    assert!(win.patterns.waiting.is_empty());
    assert!(library_names(&state).is_empty());
    apply(&mut win, &state, add(None));
    apply(&mut win, &state, add(Some(ImportTaken::KeepBoth)));
    assert_eq!(library_names(&state), ["ANSI31_2"]);
}

#[test]
fn hatching_from_this_drawing_draws_the_drawing_s_lines() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = drawing(dir.path());
    let mut win = Window::default();
    win.open_on(Place::Patterns(PatternPlace::Drawing));
    let asked = apply(
        &mut win,
        &state,
        act(PatternAction::HatchDrawing("brick".into())),
    );
    let [Request::HatchDrawing(def)] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    let library = &state.defaults().library;
    let metric = state.session().document().units().metric();
    let mut memory = Memory::default();
    memory.set_fill(FillChoice::Named("BRICK".into()));
    memory.drawing = Some(def.clone());
    let lines = |m: &Memory| match m.hatch(vec![square()], Ccs::default(), metric, library) {
        Ok(HatchEntity {
            fill: HatchFill::Pattern(p),
            ..
        }) => p.definition(metric).expect("named"),
        other => panic!("{other:?}"),
    };
    assert!(lines(&memory).same_lines(def));
    // Choosing another fill forgets the drawing's pattern.
    memory.set_fill(FillChoice::Solid);
    memory.set_fill(FillChoice::Named("BRICK".into()));
    assert!(memory.drawing.is_none());
    let library_brick = pattern_def(library, "BRICK").expect("library");
    assert!(lines(&memory).same_lines(&library_brick));
}

#[test]
fn the_selected_hatches_name_their_patterns_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut state = drawing(dir.path());
    state.select_all();
    let names = selected_pattern_names(state.session().document(), state.selection());
    assert_eq!(names, ["ANSI31", "BRICK", "MYPAT"]);
}
