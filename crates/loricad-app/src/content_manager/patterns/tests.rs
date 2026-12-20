use super::super::tests::{apply, frame};
use super::super::{Place, Request, View, Window};
use super::import::{draft_metric, draft_names, metric_by_name};
use super::{Chosen, PatternAction, PatternPlace};
use crate::content_manager::actions::Action;
use crate::hatch_memory::{pattern_def, FillChoice, Memory};
use crate::library_cmd_tests::app_with_library;
use crate::state::AppState;

const PAT: &str = "\
;; A file as AutoCAD writes them
*ANSI31, ANSI Iron, Brick, Stone masonry
45, 0,0, 0,3.175

*BRICK, Brick wall
0, 0,0, 0,6.35
90, 0,0, 6.35,6.35, 6.35,-6.35
";

fn act(a: PatternAction) -> Vec<Action> {
    vec![Action::Pattern(a)]
}

/// A window with BRICK imported from `acadiso.pat` into My patterns.
fn imported(dir: &std::path::Path) -> (AppState, Window) {
    let state = app_with_library(dir);
    let mut win = Window::default();
    win.start_pattern_import("acadiso.pat", PAT);
    win.patterns.import.as_mut().unwrap().folder = String::new();
    apply(&mut win, &state, act(PatternAction::RunImport));
    (state, win)
}

#[test]
fn a_pat_file_offers_its_patterns_but_not_the_built_in_names() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = app_with_library(dir.path());
    let mut win = Window::default();
    win.start_pattern_import("acadiso.pat", PAT);
    assert!(win.open);
    assert_eq!(
        win.place,
        Place::Patterns(PatternPlace::Mine(String::new()))
    );
    assert_eq!(
        draft_names(&win),
        [("ANSI31".to_owned(), false), ("BRICK".to_owned(), true)]
    );
    assert_eq!(draft_metric(&win), Some(true));
    frame(&mut win, &state);
    apply(&mut win, &state, act(PatternAction::RunImport));
    assert!(win.patterns.import.is_none());
    assert_eq!(
        win.place,
        Place::Patterns(PatternPlace::Mine("acadiso".into()))
    );
    let brick = pattern_def(&state.defaults().library, "brick").expect("imported");
    assert!(brick.metric);
    assert!(win.status.contains('1'), "{}", win.status);
}

#[test]
fn the_unit_is_guessed_from_the_file_name() {
    assert!(metric_by_name("acadiso.pat"));
    assert!(metric_by_name("MyISO-patterns.PAT"));
    assert!(!metric_by_name("acad.pat"));
    let dir = tempfile::tempdir().expect("temp dir");
    let mut win = Window::default();
    win.start_pattern_import("nothing.pat", ";; no patterns\n");
    assert!(win.patterns.import.is_none());
    let _ = dir;
}

#[test]
fn every_pattern_place_and_view_draws_without_trouble() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (state, mut win) = imported(dir.path());
    let id = state
        .defaults()
        .library
        .with(|l| l.patterns()[0].id)
        .expect("a pattern");
    apply(
        &mut win,
        &state,
        act(PatternAction::Favourite(vec!["ANSI31".into()], true)),
    );
    for view in [View::Grid, View::List] {
        win.view = view;
        for (place, chosen) in [
            (PatternPlace::Mine(String::new()), Chosen::Library(id)),
            (PatternPlace::BuiltIn, Chosen::BuiltIn("STANDARD".into())),
            (PatternPlace::Favourites, Chosen::BuiltIn("ANSI31".into())),
            (PatternPlace::Recent, Chosen::BuiltIn("ANSI31".into())),
        ] {
            win.open_on(Place::Patterns(place));
            win.patterns.chosen = Some(chosen);
            assert!(frame(&mut win, &state).is_empty());
        }
    }
    apply(&mut win, &state, act(PatternAction::Delete(vec![id])));
    win.open_on(Place::Patterns(PatternPlace::Trash));
    win.patterns.chosen = Some(Chosen::Trashed(id));
    frame(&mut win, &state);
    apply(&mut win, &state, act(PatternAction::Restore(vec![id])));
    assert!(pattern_def(&state.defaults().library, "BRICK").is_some());
}

#[test]
fn hatching_with_a_library_pattern_is_asked_of_the_app() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = imported(dir.path());
    let asked = apply(&mut win, &state, act(PatternAction::Hatch("BRICK".into())));
    assert_eq!(asked, [Request::Hatch("BRICK".into())]);
    // HATCH and HPNAME know the library's patterns.
    let library = &state.defaults().library;
    assert_eq!(
        Memory::choice_named_in("brick", library),
        Some(FillChoice::Named("BRICK".into()))
    );
    let memory = Memory {
        fill: FillChoice::Named("BRICK".into()),
        ..Memory::default()
    };
    assert!(memory
        .hatch(Vec::new(), loricad_core::Ccs::WORLD, true, library)
        .is_ok());
    crate::sysvars::table()
        .set("HPNAME", "Brick", &mut state)
        .unwrap();
    assert_eq!(state.defaults().hatch.get().name(), "BRICK");
}

#[test]
fn a_pattern_is_renamed_described_and_moved_to_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (state, mut win) = imported(dir.path());
    let id = state
        .defaults()
        .library
        .with(|l| l.patterns()[0].id)
        .expect("a pattern");
    apply(
        &mut win,
        &state,
        act(PatternAction::Rename(id, "Wall".into())),
    );
    apply(
        &mut win,
        &state,
        act(PatternAction::Describe(id, "Bricks".into())),
    );
    apply(&mut win, &state, act(PatternAction::SetMetric(id, false)));
    apply(
        &mut win,
        &state,
        act(PatternAction::NewFolder("Masonry".into())),
    );
    apply(
        &mut win,
        &state,
        act(PatternAction::Move(vec![id], "Masonry".into())),
    );
    let wall = state
        .defaults()
        .library
        .with(|l| l.pattern(id))
        .unwrap()
        .unwrap();
    assert_eq!(wall.name(), "Wall");
    assert_eq!(wall.definition.description, "Bricks");
    assert!(!wall.definition.metric);
    assert_eq!(wall.folder, "Masonry");
    apply(
        &mut win,
        &state,
        act(PatternAction::DeleteFolder("Masonry".into())),
    );
    assert!(pattern_def(&state.defaults().library, "Wall").is_none());
}
