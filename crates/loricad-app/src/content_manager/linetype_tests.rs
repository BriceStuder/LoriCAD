//! Linetypes in the Content Manager, through the shared `shelf` code.

use loricad_core::linetype::LinetypeDef;
use loricad_core::StrokeElement;

use super::super::shelf::import::draft_names;
use super::super::shelf::{Chosen, ShelfAction, ShelfPlace};
use super::super::tests::{apply, frame};
use super::super::{Place, Request, View, Window};
use super::{Linetypes, Loaded};
use crate::content_manager::actions::Action;
use crate::library_cmd_tests::app_with_library;
use crate::state::AppState;

const LIN: &str = "\
;; As AutoCAD's acad.lin, in inches
*HIDDEN,Hidden __ __ __ __
A,.25,-.125

*FENCE,Fence ----x----x----
A,.25,-.1,[\"x\",STANDARD,S=.1,X=-.05,Y=-.05],-.1
";

fn act(a: ShelfAction) -> Vec<Action> {
    vec![Action::Linetype(a)]
}

/// A window with FENCE imported from `acad.lin` into My linetypes.
fn imported(dir: &std::path::Path) -> (AppState, Window) {
    let state = app_with_library(dir);
    let mut win = Window::default();
    win.start_shelf_import::<Linetypes>("acad.lin", LIN);
    win.linetypes.import.as_mut().unwrap().folder = String::new();
    apply(&mut win, &state, act(ShelfAction::RunImport));
    (state, win)
}

fn fence(state: &AppState) -> Option<LinetypeDef> {
    let library = &state.defaults().library;
    library
        .with(|l| l.find_live::<LinetypeDef>("fence"))
        .unwrap()
}

#[test]
fn a_lin_file_offers_its_linetypes_but_not_the_built_in_names() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state = app_with_library(dir.path());
    let mut win = Window::default();
    win.start_shelf_import::<Linetypes>("acad.lin", LIN);
    assert_eq!(win.place, Place::Linetypes(ShelfPlace::Mine(String::new())));
    let names = draft_names::<Linetypes>(&win);
    assert_eq!(names, [("HIDDEN".into(), false), ("FENCE".into(), true)]);
    frame(&mut win, &state);
    apply(&mut win, &state, act(ShelfAction::RunImport));
    assert!(win.linetypes.import.is_none());
    assert_eq!(win.place, Place::Linetypes(ShelfPlace::Mine("acad".into())));
    let fence = fence(&state).expect("imported");
    assert!(!fence.metric, "acad.lin is in inches");
    assert!(fence.complex);
    win.start_shelf_import::<Linetypes>("empty.lin", ";; nothing\n");
    assert!(win.linetypes.import.is_none());
}

#[test]
fn every_linetype_place_and_view_draws_without_trouble() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (state, mut win) = imported(dir.path());
    let library = &state.defaults().library;
    let id = library
        .with(|l| l.live::<LinetypeDef>()[0].id)
        .expect("a linetype");
    let favourite = ShelfAction::Favourite(vec!["HIDDEN2".into()], true);
    apply(&mut win, &state, act(favourite));
    for view in [View::Grid, View::List] {
        win.view = view;
        for (place, chosen) in [
            (ShelfPlace::Mine(String::new()), Chosen::Library(id)),
            (ShelfPlace::BuiltIn, Chosen::BuiltIn("CENTER".into())),
            (ShelfPlace::Favourites, Chosen::BuiltIn("HIDDEN2".into())),
            (ShelfPlace::Recent, Chosen::BuiltIn("HIDDEN2".into())),
        ] {
            win.open_on(Place::Linetypes(place));
            win.linetypes.chosen = Some(chosen);
            assert!(frame(&mut win, &state).is_empty());
        }
    }
    win.linetypes.offer = Some("FENCE".into());
    assert!(frame(&mut win, &state).is_empty());
    apply(&mut win, &state, act(ShelfAction::Delete(vec![id])));
    win.open_on(Place::Linetypes(ShelfPlace::Trash));
    win.linetypes.chosen = Some(Chosen::Trashed(id));
    frame(&mut win, &state);
    apply(&mut win, &state, act(ShelfAction::Restore(vec![id])));
    assert!(fence(&state).is_some());
}

#[test]
fn a_linetype_is_loaded_sized_for_the_drawing_and_replaced_only_when_agreed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = imported(dir.path());
    let asked = apply(
        &mut win,
        &state,
        act(ShelfAction::Use("FENCE".into(), false)),
    );
    assert_eq!(asked, [Request::LoadLinetype("FENCE".into(), false)]);
    let metric = state.session().document().units().metric();
    let factor = if metric { 25.4 } else { 1.0 };
    let elements = |state: &AppState| {
        let table = state.session().document().linetypes().clone();
        table.named("FENCE").map(|r| r.elements.clone())
    };
    assert!(matches!(
        state.load_library_linetype("FENCE", false),
        Loaded::Said(_)
    ));
    let loaded = elements(&state).expect("loaded");
    assert_eq!(loaded[0], StrokeElement::Dash(0.25 * factor));
    // Loading it again changes nothing.
    assert!(matches!(
        state.load_library_linetype("fence", false),
        Loaded::Said(_)
    ));
    // Once the library says millimetres (acad.lin is in inches), the pattern
    // differs: ask first.
    let library = std::sync::Arc::clone(state.defaults());
    let id = library
        .library
        .with(|l| l.live::<LinetypeDef>()[0].id)
        .unwrap();
    apply(&mut win, &state, act(ShelfAction::SetMetric(id, true)));
    let answer = state.load_library_linetype("FENCE", false);
    assert_eq!(answer, Loaded::Differs("FENCE".into()));
    win.linetype_loaded(answer);
    assert_eq!(win.linetypes.offer.as_deref(), Some("FENCE"));
    assert!(matches!(
        state.load_library_linetype("FENCE", true),
        Loaded::Said(_)
    ));
    assert_ne!(elements(&state), Some(loaded));
    // A built-in one loads too, and both are in Recent.
    assert!(matches!(
        state.load_library_linetype("HIDDEN2", false),
        Loaded::Said(_)
    ));
    assert!(state
        .session()
        .document()
        .linetypes()
        .named("HIDDEN2")
        .is_some());
    let recents = library
        .library
        .with(|l| l.recents_of::<LinetypeDef>().to_vec());
    assert_eq!(recents.unwrap(), ["hidden2", "fence"]);
}
