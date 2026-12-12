//! Dimension styles in the Content Manager, through the shared `shelf` code.

use loricad_commands::{SetDimStyles, SetTextStyles};
use loricad_content::library::{DimStyleDef, DimStyles};
use loricad_core::{DimStyle, TextStyle, TextStyleId};

use super::super::shelf::{Chosen, ShelfAction, ShelfPlace};
use super::super::tests::{apply, frame};
use super::super::{Loaded, Place, Request, View, Window};
use crate::content_manager::actions::Action;
use crate::library_cmd_tests::app_with_library;
use crate::state::AppState;

fn act(a: ShelfAction) -> Vec<Action> {
    vec![Action::DimStyle(a)]
}

/// Gives the drawing a text style "Plans" this wide and a dimension style
/// "Cotes" that writes in it with arrows twice that size, in place of what
/// they were.
fn set_cotes(state: &mut AppState, width: f64) {
    let doc = state.session().document();
    let mut next = doc.next_text_style_id();
    let current = doc.current_text_style();
    let mut texts = doc.text_styles().to_vec();
    // Keeps the id of the "Plans" there is, so the styles that use it stay valid.
    let id = match texts.iter().find(|s| s.name == "Plans") {
        Some(old) => old.id,
        None => {
            next += 1;
            TextStyleId(next - 1)
        }
    };
    texts.retain(|s| s.name != "Plans");
    let mut plans = TextStyle::new(id, "Plans");
    plans.width_factor = width;
    texts.push(plans);
    state.perform(SetTextStyles::new(texts, current, next));
    let doc = state.session().document();
    let style = DimStyle {
        name: "Cotes".into(),
        text_style: id,
        arrow_size: 2.0 * width,
        ..DimStyle::default()
    };
    let mut dims = doc.dim_styles().to_vec();
    dims.retain(|s| s.name != "Cotes");
    dims.push(style.clone());
    let current = doc.dim_style().clone();
    state.perform(SetDimStyles::new("Test", dims, current, Vec::new()));
}

/// The width of the drawing's text style "Plans", and the id of the text
/// style the dimension style "Cotes" uses.
fn plans_width(state: &AppState) -> Option<(f64, TextStyleId)> {
    let doc = state.session().document();
    let plans = doc.text_style_named("Plans")?;
    Some((plans.width_factor, plans.id))
}

fn cotes_text(state: &AppState) -> Option<TextStyleId> {
    let doc = state.session().document();
    doc.dim_style_named("Cotes").map(|s| s.text_style)
}

/// A window with the drawing's "Cotes" (over "Plans", 0.8 wide) added to
/// My dimension styles.
fn added(dir: &std::path::Path) -> (AppState, Window) {
    let mut state = app_with_library(dir);
    set_cotes(&mut state, 0.8);
    let mut win = Window::default();
    win.open_on(Place::DimStyles(ShelfPlace::Drawing));
    assert!(frame(&mut win, &state).is_empty());
    let add = ShelfAction::AddFromDrawing("Cotes".into(), None);
    apply(&mut win, &state, act(add));
    (state, win)
}

#[test]
fn a_drawing_style_goes_to_the_library_and_every_place_draws_as_a_list() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (state, mut win) = added(dir.path());
    let library = &state.defaults().library;
    let id = library
        .with(|l| l.live::<DimStyleDef>()[0].id)
        .expect("a dimension style");
    // Thumbnails asked for: a dimension style is still shown as a list.
    win.view = View::Grid;
    for (place, chosen) in [
        (ShelfPlace::Mine(String::new()), Chosen::Library(id)),
        (ShelfPlace::Drawing, Chosen::Drawing("Cotes".into())),
    ] {
        win.open_on(Place::DimStyles(place));
        win.dim_styles.chosen = Some(chosen);
        assert!(frame(&mut win, &state).is_empty());
    }
    // A dimension style without an import has no file to ask for.
    assert!(apply(&mut win, &state, act(ShelfAction::PickFile)).is_empty());
}

#[test]
fn a_dimension_style_loads_with_its_text_style_and_replaces_only_when_agreed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = added(dir.path());
    win.open_on(Place::DimStyles(ShelfPlace::Mine(String::new())));
    let asked = apply(
        &mut win,
        &state,
        act(ShelfAction::Use("Cotes".into(), false)),
    );
    assert_eq!(asked, [Request::LoadDimStyle("Cotes".into(), false)]);
    // The same style: nothing to do.
    let answer = state.load_library_dim_style("cotes", false);
    assert!(matches!(answer, Loaded::Said(_)));
    // Other arrows: the drawing's dimension style differs (its text style's
    // own settings would not: the drawing keeps its own).
    set_cotes(&mut state, 1.0);
    let answer = state.load_library_dim_style("Cotes", false);
    assert_eq!(answer, Loaded::Differs("Cotes".into()));
    win.shelf_loaded::<DimStyles>(answer);
    assert_eq!(win.dim_styles.offer.as_deref(), Some("Cotes"));
    assert!(frame(&mut win, &state).is_empty());
    // Agreed: the drawing keeps its own "Plans" (1.0), which "Cotes" now uses.
    state.load_library_dim_style("Cotes", true);
    let (width, plans) = plans_width(&state).expect("Plans");
    assert_eq!(width, 1.0);
    assert_eq!(cotes_text(&state), Some(plans));
    let doc = state.session().document();
    assert_eq!(
        doc.dim_style_named("Cotes").map(|s| s.arrow_size),
        Some(1.6)
    );
    // Now the same, whatever the text style's width: nothing to ask.
    let answer = state.load_library_dim_style("Cotes", false);
    assert!(matches!(answer, Loaded::Said(_)));
}

#[test]
fn a_dimension_style_brings_its_text_style_into_a_drawing_without_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let _added = added(dir.path());
    // A new drawing on the same library has neither "Cotes" nor "Plans".
    let mut state = app_with_library(dir.path());
    assert!(plans_width(&state).is_none());
    let answer = state.load_library_dim_style("Cotes", false);
    assert!(matches!(answer, Loaded::Said(_)));
    let (width, plans) = plans_width(&state).expect("Plans came in");
    assert_eq!(width, 0.8);
    assert_eq!(cotes_text(&state), Some(plans));
    // One undo step takes both away.
    state.undo();
    assert!(plans_width(&state).is_none() && cotes_text(&state).is_none());
}
