use std::path::PathBuf;

use opendraft_commands::Reply;
use opendraft_core::{Entity, ImageAdjustDraft, ImageEntity};
use tempfile::TempDir;

use super::*;
use crate::state::AppState;

/// A drawing with two attached copies of one picture.
fn drawing() -> (AppState, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("plan.png");
    image::RgbaImage::from_pixel(10, 8, image::Rgba([10, 20, 30, 255]))
        .save(&path)
        .unwrap();
    let typed = path.to_string_lossy().replace('\\', "/");
    let mut state = AppState::new();
    for at in ["0,0", "20,0"] {
        state.start_command("-IMAGE", crate::image_cmd::image_attach_line);
        state.settle_command();
        for answer in [typed.as_str(), at, "1", "0"] {
            state.cmd_submit(answer);
            state.settle_command();
        }
    }
    (state, dir)
}

fn pictures(state: &AppState) -> Vec<ImageEntity> {
    state
        .session()
        .document()
        .objects()
        .iter()
        .filter_map(|o| match &o.entity {
            Entity::Image(i) => Some((**i).clone()),
            _ => None,
        })
        .collect()
}

fn levels(state: &AppState) -> Vec<(u8, u8)> {
    pictures(state)
        .iter()
        .map(|i| (i.brightness, i.contrast))
        .collect()
}

fn dialog(state: &mut AppState) -> ImageAdjustDraft {
    state.select_all();
    state.start_command("IMAGEADJUST", image_adjust);
    state.settle_command();
    state
        .waiting()
        .and_then(|ask| ask.image_adjust.clone())
        .map(|draft| *draft)
        .expect("the Image Adjust dialog")
}

#[test]
fn the_dialog_opens_on_the_first_pictures_levels_and_file() {
    let (mut state, _dir) = drawing();
    let draft = dialog(&mut state);
    assert_eq!((draft.brightness, draft.contrast), (50, 50));
    assert!(draft.file.ends_with("plan.png"), "{}", draft.file);
}

#[test]
fn ok_sets_every_selected_picture_in_one_undo_step() {
    let (mut state, _dir) = drawing();
    let mut draft = dialog(&mut state);
    draft.brightness = 80;
    draft.contrast = 30;
    state.reply(Reply::ImageAdjust(Box::new(draft)));
    state.settle_command();
    assert_eq!(levels(&state), vec![(80, 30), (80, 30)]);
    assert_eq!(state.session().document().validate(), Ok(()));
    state.undo();
    assert_eq!(levels(&state), vec![(50, 50), (50, 50)]);
    state.redo();
    assert_eq!(levels(&state), vec![(80, 30), (80, 30)]);
}

#[test]
fn cancelling_the_dialog_changes_nothing() {
    let (mut state, _dir) = drawing();
    dialog(&mut state);
    state.cancel_command();
    state.settle_command();
    assert_eq!(levels(&state), vec![(50, 50), (50, 50)]);
}

#[test]
fn the_command_line_sets_one_value_and_keeps_the_other() {
    let (mut state, _dir) = drawing();
    state.select_all();
    state.start_command("-IMAGEADJUST", image_adjust_line);
    state.settle_command();
    state.answer_keyword("Brightness");
    state.settle_command();
    state.cmd_submit("75");
    state.settle_command();
    assert_eq!(levels(&state), vec![(75, 50), (75, 50)]);

    state.select_all();
    state.start_command("-IMAGEADJUST", image_adjust_line);
    state.settle_command();
    state.answer_keyword("Contrast");
    state.settle_command();
    state.cmd_submit("20");
    state.settle_command();
    assert_eq!(levels(&state), vec![(75, 20), (75, 20)]);
}

#[test]
fn a_value_outside_0_to_100_changes_nothing() {
    let (mut state, _dir) = drawing();
    for value in ["101", "-1"] {
        state.select_all();
        state.start_command("-IMAGEADJUST", image_adjust_line);
        state.settle_command();
        state.answer_keyword("Brightness");
        state.settle_command();
        state.cmd_submit(value);
        state.settle_command();
        assert_eq!(levels(&state), vec![(50, 50), (50, 50)], "{value}");
    }
}

#[test]
fn nothing_but_pictures_is_adjusted() {
    let mut state = AppState::new();
    state.start_command("T", |ed| {
        ed.transaction("line", |tx| {
            tx.add(Entity::Line {
                start: opendraft_core::Point::new(0.0, 0.0),
                end: opendraft_core::Point::new(1.0, 0.0),
            });
            Ok(())
        })?;
        Ok(())
    });
    state.settle_command();
    state.select_all();
    state.start_command("IMAGEADJUST", image_adjust);
    state.settle_command();
    assert!(state.waiting().is_none(), "no dialog for a line");
}

#[test]
fn fade_is_set_on_the_command_line_and_in_the_dialog() {
    let (mut state, _dir) = drawing();
    let fades = |state: &AppState| pictures(state).iter().map(|i| i.fade).collect::<Vec<_>>();
    state.select_all();
    state.start_command("-IMAGEADJUST", image_adjust_line);
    state.settle_command();
    state.answer_keyword("Fade");
    state.settle_command();
    state.cmd_submit("40");
    state.settle_command();
    assert_eq!(fades(&state), vec![40, 40]);
    assert_eq!(levels(&state), vec![(50, 50), (50, 50)], "the others stay");

    let mut draft = dialog(&mut state);
    assert_eq!(draft.fade, 40, "the dialog opens on the picture's fade");
    draft.fade = 0;
    state.reply(Reply::ImageAdjust(Box::new(draft)));
    state.settle_command();
    assert_eq!(fades(&state), vec![0, 0]);
}

#[test]
fn a_fade_above_100_changes_nothing() {
    let (mut state, _dir) = drawing();
    state.select_all();
    state.start_command("-IMAGEADJUST", image_adjust_line);
    state.settle_command();
    state.answer_keyword("Fade");
    state.settle_command();
    state.cmd_submit("101");
    state.settle_command();
    assert!(pictures(&state).iter().all(|i| i.fade == 0));
}
