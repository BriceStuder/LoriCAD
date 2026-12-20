//! Text styles in the Content Manager, through the shared `shelf` code.

use loricad_commands::SetTextStyles;
use loricad_content::library::{TextStyleDef, TextStyles};
use loricad_core::{TextStyle, TextStyleId};

use super::super::shelf::{Chosen, ShelfAction, ShelfPlace};
use super::super::tests::{apply, frame};
use super::super::{Loaded, Place, Request, View, Window};
use crate::content_manager::actions::Action;
use crate::library_cmd_tests::app_with_library;
use crate::state::AppState;

fn act(a: ShelfAction) -> Vec<Action> {
    vec![Action::TextStyle(a)]
}

/// Gives the drawing a style "Plans" this wide, in place of the one it had.
fn set_plans(state: &mut AppState, width: f64) {
    let doc = state.session().document();
    let next = doc.next_text_style_id();
    let current = doc.current_text_style();
    let mut styles = doc.text_styles().to_vec();
    styles.retain(|s| s.name != "Plans");
    let mut style = TextStyle::new(TextStyleId(next), "Plans");
    style.width_factor = width;
    styles.push(style);
    state.perform(SetTextStyles::new(styles, current, next + 1));
}

fn width(state: &AppState, name: &str) -> Option<f64> {
    let doc = state.session().document();
    doc.text_style_named(name).map(|s| s.width_factor)
}

/// A window with the drawing's "Plans" (0.8 wide) added to My text styles.
fn added(dir: &std::path::Path) -> (AppState, Window) {
    let mut state = app_with_library(dir);
    set_plans(&mut state, 0.8);
    let mut win = Window::default();
    win.open_on(Place::TextStyles(ShelfPlace::Drawing));
    assert!(frame(&mut win, &state).is_empty());
    let add = ShelfAction::AddFromDrawing("Plans".into(), None);
    apply(&mut win, &state, act(add));
    (state, win)
}

fn library_id(state: &AppState) -> i64 {
    let library = &state.defaults().library;
    library
        .with(|l| l.live::<TextStyleDef>()[0].id)
        .expect("a text style")
}

#[test]
fn a_drawing_style_goes_to_the_library_and_every_place_draws_as_a_list() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (state, mut win) = added(dir.path());
    let id = library_id(&state);
    let library = &state.defaults().library;
    let kept = library.with(|l| l.shelved::<TextStyleDef>(id)).unwrap();
    assert_eq!(kept.expect("kept").name(), "Plans");
    apply(
        &mut win,
        &state,
        act(ShelfAction::Favourite(vec!["Plans".into()], true)),
    );
    // Thumbnails asked for: a text style is still shown as a list.
    win.view = View::Grid;
    for (place, chosen) in [
        (ShelfPlace::Mine(String::new()), Chosen::Library(id)),
        (ShelfPlace::Drawing, Chosen::Drawing("Plans".into())),
        (ShelfPlace::Favourites, Chosen::Library(id)),
        (ShelfPlace::Recent, Chosen::Library(id)),
    ] {
        win.open_on(Place::TextStyles(place));
        win.text_styles.chosen = Some(chosen);
        assert!(frame(&mut win, &state).is_empty());
    }
    apply(&mut win, &state, act(ShelfAction::Delete(vec![id])));
    win.open_on(Place::TextStyles(ShelfPlace::Trash));
    win.text_styles.chosen = Some(Chosen::Trashed(id));
    assert!(frame(&mut win, &state).is_empty());
    // A style without an import has no file to ask for.
    assert!(apply(&mut win, &state, act(ShelfAction::PickFile)).is_empty());
    // This drawing's button opens the Text Style dialog.
    let asked = apply(&mut win, &state, act(ShelfAction::OpenManager));
    assert_eq!(asked, [Request::Run("annotate.textstyle")]);
}

#[test]
fn a_text_style_is_loaded_and_replaced_only_when_agreed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = added(dir.path());
    win.open_on(Place::TextStyles(ShelfPlace::Mine(String::new())));
    let asked = apply(
        &mut win,
        &state,
        act(ShelfAction::Use("Plans".into(), false)),
    );
    assert_eq!(asked, [Request::LoadTextStyle("Plans".into(), false)]);
    let answer = state.load_library_text_style("plans", false);
    assert!(matches!(answer, Loaded::Said(_)), "the same: nothing to do");
    set_plans(&mut state, 1.0);
    let answer = state.load_library_text_style("Plans", false);
    assert_eq!(answer, Loaded::Differs("Plans".into()));
    win.shelf_loaded::<TextStyles>(answer);
    assert_eq!(win.text_styles.offer.as_deref(), Some("Plans"));
    assert!(frame(&mut win, &state).is_empty());
    state.load_library_text_style("Plans", true);
    assert_eq!(width(&state, "Plans"), Some(0.8));
    // Under another name it comes in as a new style.
    let id = library_id(&state);
    apply(
        &mut win,
        &state,
        act(ShelfAction::Rename(id, "Notes".into())),
    );
    state.load_library_text_style("Notes", false);
    assert_eq!(width(&state, "Notes"), Some(0.8));
    let library = &state.defaults().library;
    let recents = library.with(|l| l.recents_of::<TextStyleDef>().to_vec());
    // Recent follows the rename.
    assert_eq!(recents.unwrap(), ["notes"]);
}
