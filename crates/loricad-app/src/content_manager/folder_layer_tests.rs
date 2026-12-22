use loricad_content::library::FolderLayer;
use loricad_core::Color;

use super::super::tests::{apply, frame, setup};
use super::*;
use crate::content_manager::{Place, Request};
use crate::state::AppState;

fn layer_set(state: &AppState, path: &str) -> Option<FolderLayer> {
    let read = state.defaults().library.with(|lib| {
        let layers = lib.folder_layers().iter();
        layers
            .filter(|(p, _)| p == path)
            .map(|(_, l)| l.clone())
            .next()
    });
    read.expect("library opens")
}

#[test]
fn a_new_name_is_kept_and_added_to_the_drawing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = setup(dir.path());
    apply(&mut win, &state, vec![Action::NewFolder("Water".into())]);
    let new = Action::NewFolderLayer("Water".into(), "Pipes".into());
    let asked = apply(&mut win, &state, vec![new]);
    assert_eq!(asked, [Request::AddLayer("Pipes".into())]);
    assert_eq!(
        layer_set(&state, "Water"),
        Some(FolderLayer::plain("Pipes"))
    );
    let current = state.session().document().current_layer();
    state.add_layer_named("Pipes");
    state.add_layer_named("pipes");
    let doc = state.session().document();
    let made = named(doc, "Pipes").expect("made");
    assert!(FolderLayer::of(doc, made).same_as(&FolderLayer::plain("Pipes")));
    assert_eq!(doc.current_layer(), current);
    let same = doc
        .layers()
        .iter()
        .filter(|l| l.name.eq_ignore_ascii_case("pipes"));
    assert_eq!(same.count(), 1);

    // A folder that is not there: nothing is asked of the drawing.
    let gone = Action::NewFolderLayer("Gone".into(), "Pipes".into());
    assert!(apply(&mut win, &state, vec![gone]).is_empty());
    assert!(!win.status.is_empty());
}

#[test]
fn a_typed_name_picks_the_drawings_layer_makes_one_or_is_refused() {
    let mut state = AppState::new();
    state.add_layer_named("Pipes");
    let doc = state.session().document();
    let own = FolderLayer::plain("Pipes");
    let named = |own, text| named_layer(doc, "Water", own, text);
    assert!(matches!(
        named(None, " PIPES "),
        Ok(Some(Action::SetFolderLayer(_, Some(l)))) if l.name == "Pipes"
    ));
    assert!(matches!(
        named(None, "Valves"),
        Ok(Some(Action::NewFolderLayer(_, name))) if name == "Valves"
    ));
    assert!(matches!(named(Some(&own), "pipes"), Ok(None)));
    assert!(matches!(
        named(Some(&own), " "),
        Ok(Some(Action::SetFolderLayer(_, None)))
    ));
    assert!(matches!(named(None, ""), Ok(None)));
    assert!(matches!(named(None, "a|b"), Err(BadName::Signs)));
    assert!(matches!(
        named(None, &"x".repeat(300)),
        Err(BadName::TooLong)
    ));
}

#[test]
fn a_folders_details_draw_whatever_its_layer_is() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = setup(dir.path());
    apply(
        &mut win,
        &state,
        vec![Action::NewFolder("Water/Valves".into())],
    );
    let mut draw = |state: &AppState| {
        for path in ["Water", "Water/Valves"] {
            win.open_on(Place::Mine(path.into()));
            for _ in 0..2 {
                assert!(frame(&mut win, state).is_empty());
            }
        }
    };
    draw(&state);
    let mut blue = FolderLayer::plain("Pipes");
    blue.color = Some([0, 0, 255]);
    assert_eq!(blue.color(), Color::Rgb(0, 0, 255));
    state
        .defaults()
        .library
        .with(|lib| lib.set_folder_layer("Water", Some(&blue)))
        .expect("opens")
        .expect("sets");
    // Not in the drawing, then there with another colour.
    draw(&state);
    state.add_layer_named("Pipes");
    draw(&state);
}

#[test]
fn a_folder_chosen_among_the_contents_shows_its_own_details() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (state, mut win) = setup(dir.path());
    apply(
        &mut win,
        &state,
        vec![Action::NewFolder("Water/Valves".into())],
    );
    win.open_on(Place::default());
    let shown = |win: &Window| {
        let env = Env {
            library: &state.defaults().library,
            document: state.session().document(),
            revision: state.session().revision(),
        };
        let snap = Snapshot::take(win, &env);
        (win.folder_shown(&snap), snap.folder_items)
    };
    assert_eq!(shown(&win), (None, None));
    let choose = Action::Select(Selected::Folder("Water".into()));
    apply(&mut win, &state, vec![choose]);
    assert_eq!(shown(&win), (Some("Water".into()), Some(1)));
    for _ in 0..2 {
        assert!(frame(&mut win, &state).is_empty());
    }
    let rename = Action::RenameFolder("Water".into(), "Pipes".into());
    apply(&mut win, &state, vec![rename]);
    assert_eq!(shown(&win).0.as_deref(), Some("Pipes"));
    assert_eq!(win.place, Place::default(), "it is not opened");
    apply(&mut win, &state, vec![Action::DeleteFolder("Pipes".into())]);
    assert_eq!(shown(&win).0, None);
}

#[test]
fn the_right_click_menu_opens_the_folder_with_the_field_ready() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (state, mut win) = setup(dir.path());
    apply(&mut win, &state, vec![Action::NewFolder("Water".into())]);
    win.search = "box".into();
    apply(
        &mut win,
        &state,
        vec![Action::EditFolderLayer("Water".into())],
    );
    assert_eq!(win.place, Place::Mine("Water".into()));
    assert!(win.search.is_empty());
    frame(&mut win, &state);
    assert!(!win.folder_layer.focus, "the field was given the keys");
}
