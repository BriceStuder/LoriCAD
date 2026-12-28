//! The Edit Attributes dialog drawn by the whole app while INSERT waits for
//! the values, with the keys going through as typed.

use super::content_rename::frame_with_windows;
use super::*;
use crate::attribute_flow_tests::{last_insert_values, tag_block};

/// An app inserting block "Tag" (its attribute typed with the ATTDEF
/// `modes`), placed, with the dialog drawn for two frames.
fn inserting(modes: &[&str]) -> (LoriCADApp, egui::Context) {
    let mut app = app();
    app.state = tag_block(modes);
    app.state
        .start_command("INSERT", crate::insert_cmd::insert_block);
    app.state.settle_command();
    for answer in ["tag", "10,10"] {
        app.state.cmd_submit(answer);
        app.state.settle_command();
    }
    let ctx = egui::Context::default();
    frame_with_windows(&mut app, &ctx, Vec::new(), 0.0);
    frame_with_windows(&mut app, &ctx, Vec::new(), 0.02);
    assert!(
        app.state.command_dialogs.values.is_some(),
        "the dialog is open"
    );
    (app, ctx)
}

fn finish(app: &mut LoriCADApp, ctx: &egui::Context) {
    frame_with_windows(app, ctx, Vec::new(), 0.08);
    app.state.settle_command();
    assert!(!app.state.command_running());
}

#[test]
fn typing_goes_to_the_first_field_and_enter_inserts_it() {
    let (mut app, ctx) = inserting(&[]);
    frame_with_windows(&mut app, &ctx, vec![Event::Text("X".into())], 0.04);
    assert_eq!(app.state.cmdline.input, "", "the field has the typing");
    frame_with_windows(&mut app, &ctx, key(Key::Enter), 0.06);
    finish(&mut app, &ctx);
    assert_eq!(last_insert_values(&app.state), ["n/aX"]);
}

#[test]
fn an_invisible_attribute_is_shown_with_its_mark() {
    let (mut app, ctx) = inserting(&["I"]);
    frame_with_windows(&mut app, &ctx, key(Key::Enter), 0.04);
    finish(&mut app, &ctx);
    assert_eq!(last_insert_values(&app.state), ["n/a"]);
}

#[test]
fn escape_inserts_the_defaults() {
    let (mut app, ctx) = inserting(&[]);
    frame_with_windows(&mut app, &ctx, vec![Event::Text("X".into())], 0.04);
    frame_with_windows(&mut app, &ctx, key(Key::Escape), 0.06);
    finish(&mut app, &ctx);
    assert_eq!(last_insert_values(&app.state), ["n/a"]);
}

/// The value of the first row, as runs, while the dialog is open.
fn runs(app: &LoriCADApp) -> Vec<loricad_core::block::FieldRun> {
    app.state
        .command_dialogs
        .values
        .as_ref()
        .map(|form| form.draft.rows[0].runs.clone())
        .expect("the dialog is open")
}

#[test]
fn a_field_takes_text_after_it_and_goes_whole_with_backspace() {
    use loricad_core::block::{DataField, FieldRun, FieldValue};
    let (mut app, ctx) = inserting(&[]);
    let field = DataField::new("AcVar", "x", Some(FieldValue::Text("12".into())));
    if let Some(form) = app.state.command_dialogs.values.as_mut() {
        form.draft.rows[0].runs = vec![FieldRun::Field(field.clone())];
    }
    frame_with_windows(&mut app, &ctx, key(Key::End), 0.04);
    frame_with_windows(&mut app, &ctx, vec![Event::Text("m".into())], 0.06);
    assert_eq!(
        runs(&app),
        [
            FieldRun::Field(field.clone()),
            FieldRun::Literal("m".into())
        ],
        "text right after the field keeps it a field"
    );
    frame_with_windows(&mut app, &ctx, key(Key::Backspace), 0.08);
    assert_eq!(runs(&app), [FieldRun::Field(field)]);
    frame_with_windows(&mut app, &ctx, key(Key::Backspace), 0.10);
    assert_eq!(runs(&app), [], "one Backspace takes the whole field");
}

/// The middle height of each text the form draws, by text, once settled.
fn text_heights(app: &mut LoriCADApp) -> std::collections::HashMap<String, f32> {
    let mut form = app.state.command_dialogs.values.take().expect("open");
    let ctx = egui::Context::default();
    app.theme.apply(&ctx);
    let mut heights = std::collections::HashMap::new();
    for _ in 0..4 {
        let output = ctx.run_ui(RawInput::default(), |ui| {
            form.show(ui, &app.theme, app.state.session().document());
        });
        heights = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    t.pos.y + t.galley.size().y / 2.0,
                )),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
    }
    heights
}

#[test]
fn a_prompt_is_level_with_its_value() {
    for multiline in [false, true] {
        let (mut app, _) = inserting(&[]);
        let form = app.state.command_dialogs.values.as_mut().expect("open");
        form.draft.rows[0].multiline = multiline;
        let prompt = form.draft.rows[0].prompt.clone();
        let heights = text_heights(&mut app);
        let (label, value) = (heights[&prompt], heights["n/a"]);
        assert!(
            (label - value).abs() <= 1.0,
            "multiline {multiline}: prompt at {label}, value at {value}"
        );
        if !multiline {
            let number = heights["+1"];
            assert!(
                (number - value).abs() <= 1.0,
                "+1 at {number}, value at {value}"
            );
        }
    }
}
