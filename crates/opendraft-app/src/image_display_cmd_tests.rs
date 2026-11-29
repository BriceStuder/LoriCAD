use opendraft_core::{ImageFrameMode, ImageQuality};

use super::*;
use crate::state::AppState;

fn settings(state: &AppState) -> opendraft_core::RasterSettings {
    state.session().document().raster_settings()
}

fn frame(state: &mut AppState, answer: &str) {
    state.start_command("IMAGEFRAME", image_frame);
    state.settle_command();
    state.cmd_submit(answer);
    state.settle_command();
}

#[test]
fn the_frame_setting_is_changed_in_one_undo_step() {
    let mut state = AppState::new();
    assert_eq!(settings(&state).frame, ImageFrameMode::DisplayAndPlot);
    frame(&mut state, "0");
    assert_eq!(settings(&state).frame, ImageFrameMode::Hidden);
    frame(&mut state, "2");
    assert_eq!(settings(&state).frame, ImageFrameMode::DisplayOnly);
    state.undo();
    assert_eq!(settings(&state).frame, ImageFrameMode::Hidden);
    state.redo();
    assert_eq!(settings(&state).frame, ImageFrameMode::DisplayOnly);
    assert_eq!(state.session().document().validate(), Ok(()));
}

#[test]
fn a_frame_setting_that_is_not_0_1_or_2_changes_nothing() {
    let mut state = AppState::new();
    for answer in ["3", "-1", "1.5"] {
        frame(&mut state, answer);
        assert_eq!(
            settings(&state).frame,
            ImageFrameMode::DisplayAndPlot,
            "{answer}"
        );
    }
}

#[test]
fn enter_keeps_the_frame_setting_and_leaves_no_undo_step() {
    let mut state = AppState::new();
    state.start_command("IMAGEFRAME", image_frame);
    state.settle_command();
    state.answer_enter();
    state.settle_command();
    assert_eq!(settings(&state).frame, ImageFrameMode::DisplayAndPlot);
    assert!(
        !state.session().history().can_undo(),
        "nothing changed, nothing to undo"
    );
}

#[test]
fn the_quality_is_high_or_draft_and_undoes() {
    let mut state = AppState::new();
    assert_eq!(settings(&state).quality, ImageQuality::High);
    state.start_command("IMAGEQUALITY", image_quality);
    state.settle_command();
    state.answer_keyword("Draft");
    state.settle_command();
    assert_eq!(settings(&state).quality, ImageQuality::Draft);
    state.undo();
    assert_eq!(settings(&state).quality, ImageQuality::High);
}
