//! Table styles in the Content Manager, through the shared `shelf` code.

use loricad_commands::{SetTableStyles, SetTextStyles};
use loricad_content::library::TableStyles;
use loricad_core::{TableStyle, TextStyle, TextStyleId};

use super::super::shelf::{ShelfAction, ShelfPlace};
use super::super::tests::{apply, frame};
use super::super::{Loaded, Place, Request, Window};
use crate::content_manager::actions::Action;
use crate::library_cmd_tests::app_with_library;
use crate::state::AppState;

fn act(a: ShelfAction) -> Vec<Action> {
    vec![Action::TableStyle(a)]
}

/// Gives the drawing a text style "Plans" (0.8 wide) and a table style
/// "Tableau" that writes in it, this high.
fn set_table(state: &mut AppState, height: f64) {
    let doc = state.session().document();
    let mut next = doc.next_text_style_id();
    let current_text = doc.current_text_style();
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
    plans.width_factor = 0.8;
    texts.push(plans);
    state.perform(SetTextStyles::new(texts, current_text, next));

    let doc = state.session().document();
    let mut style = TableStyle::standard();
    style.name = "Tableau".into();
    style.text_style = id;
    style.text_height = height;
    let mut tables = doc.table_styles().to_vec();
    tables.retain(|s| s.name != "Tableau");
    tables.push(style);
    let current = doc.current_table_style().name.clone();
    state.perform(SetTableStyles::new("Test", tables, current));
}

/// A window with the drawing's "Tableau" (3 high) added to My table styles.
fn added(dir: &std::path::Path) -> (AppState, Window) {
    let mut state = app_with_library(dir);
    set_table(&mut state, 3.0);
    let mut win = Window::default();
    win.open_on(Place::TableStyles(ShelfPlace::Drawing));
    assert!(frame(&mut win, &state).is_empty());
    let add = ShelfAction::AddFromDrawing("Tableau".into(), None);
    apply(&mut win, &state, act(add));
    (state, win)
}

#[test]
fn a_table_style_loads_with_its_text_style_only_when_agreed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut state, mut win) = added(dir.path());
    win.open_on(Place::TableStyles(ShelfPlace::Mine(String::new())));
    let asked = apply(
        &mut win,
        &state,
        act(ShelfAction::Use("Tableau".into(), false)),
    );
    assert_eq!(asked, [Request::LoadTableStyle("Tableau".into(), false)]);
    // The same style: nothing to do.
    let answer = state.load_library_table_style("tableau", false);
    assert!(matches!(answer, Loaded::Said(_)));
    // Another height of that name: the drawing's style differs.
    set_table(&mut state, 5.0);
    let answer = state.load_library_table_style("Tableau", false);
    assert_eq!(answer, Loaded::Differs("Tableau".into()));
    win.shelf_loaded::<TableStyles>(answer);
    assert_eq!(win.table_styles.offer.as_deref(), Some("Tableau"));
    assert!(frame(&mut win, &state).is_empty());
    // Agreed: the style comes back at 3 high, on the drawing's "Plans".
    state.load_library_table_style("Tableau", true);
    let doc = state.session().document();
    let style = doc.table_style("Tableau").expect("Tableau");
    assert_eq!(style.text_height, 3.0);
    assert_eq!(
        style.text_style,
        doc.text_style_named("Plans").expect("Plans").id
    );
}
