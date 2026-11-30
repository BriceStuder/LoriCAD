//! The Edit Attributes dialog drawn by the whole app while INSERT waits for
//! the values, with the keys going through as typed.

use super::content_rename::frame_with_windows;
use super::*;
use crate::attribute_flow_tests::{last_insert_values, tag_block};

/// An app inserting block "Tag" (its attribute typed with the ATTDEF
/// `modes`), placed, with the dialog drawn for two frames.
fn inserting(modes: &[&str]) -> (OpenDraftApp, egui::Context) {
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

fn finish(app: &mut OpenDraftApp, ctx: &egui::Context) {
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
fn runs(app: &OpenDraftApp) -> Vec<opendraft_core::block::FieldRun> {
    app.state
        .command_dialogs
        .values
        .as_ref()
        .map(|form| form.draft.rows[0].runs.clone())
        .expect("the dialog is open")
}

#[test]
fn a_field_takes_text_after_it_and_goes_whole_with_backspace() {
    use opendraft_core::block::{DataField, FieldRun, FieldValue};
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
