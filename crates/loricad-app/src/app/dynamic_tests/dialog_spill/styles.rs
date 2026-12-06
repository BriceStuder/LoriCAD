//! The style managers and their dialogs.

use super::*;

#[test]
fn text_styles_keep_to_their_width() {
    let mut app = app();
    app.state.command_dialogs.text_styles = true;
    keeps_to_its_width(&mut app, "Text Style");
}

#[test]
fn dimension_styles_keep_to_their_width() {
    let mut app = app();
    app.state.command_dialogs.dim_manager = true;
    keeps_to_its_width(&mut app, "Dimension Style Manager");
}

#[test]
fn multileader_styles_keep_to_their_width() {
    let mut app = app();
    app.state.command_dialogs.mleader.manager = true;
    keeps_to_its_width(&mut app, "Multileader Style Manager");
}

#[test]
fn linetypes_keep_to_their_width() {
    let mut app = app();
    app.state.command_dialogs.linetypes = true;
    keeps_to_its_width(&mut app, "Linetype Manager");
}

#[test]
fn new_text_style_keeps_to_its_width() {
    let mut app = app();
    app.state.command_dialogs.text_styles = true;
    app.text_style_new = Some("Style1".into());
    keeps_to_its_width(&mut app, "New Text Style");
}

#[test]
fn dimension_style_prompts_keep_to_their_width() {
    for (rename, title) in [
        (false, "Create New Dimension Style"),
        (true, "Rename Dimension Style"),
    ] {
        let mut app = app();
        app.open_dim_prompt(rename);
        keeps_to_its_width(&mut app, title);
    }
}

#[test]
fn dimension_style_keeps_to_its_width_on_every_tab() {
    let mut app = app();
    app.state.command_dialogs.dim_style = true;
    let title = format!("Modify Dimension Style: {}", app.state.dim_style().name);
    keeps_to_its_width(&mut app, &title);
    for tab in 0..7 {
        app.dim_style_draft
            .as_mut()
            .expect("the dialog is open")
            .tab = tab;
        let spill = spill_of(&mut app, &title);
        assert!(spill < 0.5, "tab {tab} spilled {spill}");
    }
}

#[test]
fn multileader_style_prompts_keep_to_their_width() {
    for (rename, title) in [
        (false, "Create New Multileader Style"),
        (true, "Rename Multileader Style"),
    ] {
        let mut app = app();
        app.open_mleader_prompt(rename);
        keeps_to_its_width(&mut app, title);
    }
}

#[test]
fn multileader_style_keeps_to_its_width_on_every_tab() {
    let mut app = app();
    app.state.command_dialogs.mleader.style = true;
    let title = format!(
        "Modify Multileader Style: {}",
        app.state.mleader_style().name
    );
    keeps_to_its_width(&mut app, &title);
    for tab in 0..3 {
        app.mleader_windows
            .draft
            .as_mut()
            .expect("the dialog is open")
            .tab = tab;
        let spill = spill_of(&mut app, &title);
        assert!(spill < 0.5, "tab {tab} spilled {spill}");
    }
}

#[test]
fn load_linetypes_keeps_to_its_width() {
    let mut app = app();
    app.open_linetype_load();
    keeps_to_its_width(&mut app, "Load or Reload Linetypes");
}
