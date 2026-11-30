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
