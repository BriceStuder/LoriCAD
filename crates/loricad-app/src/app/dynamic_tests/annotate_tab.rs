//! The Annotate tab in the window: its style lists are there on a full HD
//! screen, and picking a style in one makes it current.
use super::*;
use crate::ribbon_style_lists::{
    DIM_STYLE_LIST, MLEADER_STYLE_LIST, TABLE_STYLE_LIST, TEXT_STYLE_LIST,
};
use loricad_core::DimStyle;
use loricad_ui::ribbon::CommandSource;

struct AllOn;

impl CommandSource for AllOn {
    fn is_enabled(&self, _: &str) -> bool {
        true
    }
    fn shortcut_text(&self, _: &str) -> Option<&str> {
        None
    }
}

/// An app on its Annotate tab.
fn on_annotate() -> LoriCADApp {
    let mut app = app();
    app.state.home = false;
    let at = app.ribbon.tabs.iter().position(|t| t.title == "Annotate");
    app.ribbon_state.active_tab = at.expect("the tab");
    app
}

/// One frame of the ribbon in a window `width` wide, with its lists, whose
/// edit is applied. Returns where the lists are; those of collapsed panels
/// are not there.
fn ribbon_frame(
    app: &mut LoriCADApp,
    ctx: &egui::Context,
    events: Vec<Event>,
    width: f32,
) -> Vec<(&'static str, Rect)> {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 800.0))),
        events,
        ..Default::default()
    };
    let (mut slots, mut edit) = (Vec::new(), None);
    ctx.run_ui(raw, |ui| {
        let ribbon = &app.ribbon;
        slots = ribbon
            .show(ui, &app.theme, &mut app.ribbon_state, &AllOn)
            .slots;
        edit = crate::ribbon_slots::show(ui, &app.theme, &app.state, &slots, None);
    })
    .drop_without_applying_deltas();
    if let Some(edit) = edit {
        app.state.apply_slot_edit(edit);
    }
    slots
}

fn lists(app: &mut LoriCADApp, width: f32) -> Vec<(&'static str, Rect)> {
    let ctx = egui::Context::default();
    app.theme.apply(&ctx);
    ribbon_frame(app, &ctx, vec![], width);
    ribbon_frame(app, &ctx, vec![], width)
}

#[test]
fn the_four_style_lists_are_in_sight_on_a_full_hd_screen() {
    let ids: Vec<_> = lists(&mut on_annotate(), 1900.0)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(
        ids,
        [
            TEXT_STYLE_LIST,
            MLEADER_STYLE_LIST,
            DIM_STYLE_LIST,
            TABLE_STYLE_LIST
        ]
    );
    let narrow = lists(&mut on_annotate(), 1100.0);
    assert!(narrow.iter().any(|(id, _)| *id == DIM_STYLE_LIST));
    assert!(!narrow.iter().any(|(id, _)| *id == TABLE_STYLE_LIST));
}

#[test]
fn a_style_picked_in_the_list_becomes_current() {
    let mut app = on_annotate();
    let fine = DimStyle {
        name: "Fine".to_owned(),
        ..DimStyle::default()
    };
    app.state.add_dim_style(fine).unwrap();
    let ctx = egui::Context::default();
    app.theme.apply(&ctx);
    ribbon_frame(&mut app, &ctx, vec![], 1900.0);
    let slots = ribbon_frame(&mut app, &ctx, vec![], 1900.0);
    let list = slots.iter().find(|(id, _)| *id == DIM_STYLE_LIST);
    let field = list.expect("the list").1;
    ribbon_frame(&mut app, &ctx, click(field.center()), 1900.0);
    ribbon_frame(&mut app, &ctx, vec![], 1900.0);
    // By name: Fine, then Standard.
    let first = field.center_bottom() + Vec2::new(0.0, 14.0);
    ribbon_frame(&mut app, &ctx, click(first), 1900.0);
    ribbon_frame(&mut app, &ctx, vec![], 1900.0);
    assert_eq!(app.state.session().document().dim_style().name, "Fine");
}
