//! Multileader styles in the Content Manager, through the shared `shelf` code.

use loricad_commands::{SetLinetypes, SetMLeaderStyles, SetTextStyles};
use loricad_content::library::{MLeaderStyleDef, MLeaderStyles};
use loricad_core::{Attr, MLeaderStyle, MLeaderStyleId, StrokeElement, TextStyle, TextStyleId};

use super::super::shelf::{ShelfAction, ShelfPlace};
use super::super::tests::{apply, frame};
use super::super::{Loaded, Place, Request, Window};
use crate::content_manager::actions::Action;
use crate::library_cmd_tests::app_with_library;
use crate::state::AppState;

fn act(a: ShelfAction) -> Vec<Action> {
    vec![Action::MLeaderStyle(a)]
}

/// Gives the drawing a text style "Plans" this wide, a linetype "Tiret", and
/// a multileader style "Repere" that writes in the one and leads with the
/// other.
fn set_leader(state: &mut AppState, width: f64) {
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
    let text = plans.id;
    texts.push(plans);
    state.perform(SetTextStyles::new(texts, current, next));

    let doc = state.session().document();
    let mut table = doc.linetypes().clone();
    let line = match table.named("Tiret").map(|r| r.id) {
        Some(id) => id,
        None => table
            .add(
                "Tiret",
                "Dashes",
                vec![StrokeElement::from_dxf(5.0).unwrap()],
            )
            .unwrap(),
    };
    let scale = doc.linetype_scale();
    state.perform(SetLinetypes::new(table, scale));

    let doc = state.session().document();
    let mut style = MLeaderStyle::new(MLeaderStyleId(0), "Repere");
    style.content.text_style = text;
    style.leader_linetype = Attr::Set(line);
    style.arrow_size = 2.0 * width;
    let mut styles = doc.mleader_styles().to_vec();
    styles.retain(|s| s.name != "Repere");
    let next = doc.next_mleader_style_id();
    style.id = MLeaderStyleId(next);
    styles.push(style);
    let current = doc.current_mleader_style();
    state.perform(SetMLeaderStyles::new(
        "Test",
        styles,
        current,
        next + 1,
        Vec::new(),
    ));
}

/// A window with the drawing's "Repere" (over "Plans", 0.8 wide) added to
/// My multileader styles.
fn added(dir: &std::path::Path) -> (AppState, Window) {
    let mut state = app_with_library(dir);
    set_leader(&mut state, 0.8);
    let mut win = Window::default();
    win.open_on(Place::MLeaderStyles(ShelfPlace::Drawing));
    assert!(frame(&mut win, &state).is_empty());
    let add = ShelfAction::AddFromDrawing("Repere".into(), None);
    apply(&mut win, &state, act(add));
    (state, win)
}

#[test]
fn a_multileader_style_loads_with_its_text_style_and_linetype_only_when_agreed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = added(dir.path());
    win.open_on(Place::MLeaderStyles(ShelfPlace::Mine(String::new())));
    let asked = apply(
        &mut win,
        &state,
        act(ShelfAction::Use("Repere".into(), false)),
    );
    assert_eq!(asked, [Request::LoadMLeaderStyle("Repere".into(), false)]);
    // The same style: nothing to do.
    let answer = state.load_library_mleader_style("repere", false);
    assert!(matches!(answer, Loaded::Said(_)));
    // Other arrows: the drawing's style differs (its text style's own
    // settings would not: the drawing keeps its own).
    set_leader(&mut state, 1.0);
    let answer = state.load_library_mleader_style("Repere", false);
    assert_eq!(answer, Loaded::Differs("Repere".into()));
    win.shelf_loaded::<MLeaderStyles>(answer);
    assert_eq!(win.mleader_styles.offer.as_deref(), Some("Repere"));
    assert!(frame(&mut win, &state).is_empty());
    // Agreed: the drawing keeps its own "Plans" (1.0), and the style uses it
    // with the leader linetype it came with.
    state.load_library_mleader_style("Repere", true);
    let doc = state.session().document();
    let plans = doc.text_style_named("Plans").expect("Plans");
    assert_eq!(plans.width_factor, 1.0);
    let style = doc.mleader_style_named("Repere").expect("Repere");
    assert_eq!(style.content.text_style, plans.id);
    let line = doc.linetypes().named("Tiret").expect("Tiret").id;
    assert_eq!(style.leader_linetype, Attr::Set(line));
    assert_eq!(style.arrow_size, 1.6);
    let answer = state.load_library_mleader_style("Repere", false);
    assert!(matches!(answer, Loaded::Said(_)));
}

#[test]
fn a_multileader_style_is_listed_as_a_list() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (state, mut win) = added(dir.path());
    let id = state
        .defaults()
        .library
        .with(|l| l.live::<MLeaderStyleDef>()[0].id)
        .expect("a multileader style");
    win.open_on(Place::MLeaderStyles(ShelfPlace::Mine(String::new())));
    win.mleader_styles.chosen = Some(super::super::shelf::Chosen::Library(id));
    assert!(frame(&mut win, &state).is_empty());
}
