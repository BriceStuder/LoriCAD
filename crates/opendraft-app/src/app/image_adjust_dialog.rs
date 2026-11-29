//! The Image Adjust dialog `IMAGEADJUST` opens: a preview of the picture at
//! the levels being set, sliders for brightness, contrast and fade, and Reset.
//! The preview is a small copy of the picture changed on the spot, so the
//! sliders move it live; the drawing changes when OK is pressed.

use std::path::PathBuf;

use eframe::egui;
use opendraft_commands::{Reply, Wants};
use opendraft_core::ImageAdjustDraft;
use opendraft_ui::widgets;
use rust_i18n::t;

use super::image_preview::Preview;
use super::OpenDraftApp;

const WIDTH: f32 = 460.0;
const NEUTRAL: u8 = opendraft_raster::NEUTRAL;
/// A picture with more pixels than this is not read for the preview.
const PREVIEW_MAX_PIXELS: u64 = 25_000_000;

/// The dialog while it is open.
pub(crate) struct Adjusting {
    pub(crate) draft: ImageAdjustDraft,
    preview: Preview,
    /// The preview has been asked for.
    started: bool,
    /// A picture is expected in the preview.
    expected: bool,
}

impl Adjusting {
    fn new(draft: ImageAdjustDraft) -> Self {
        Self {
            draft,
            preview: Preview::default(),
            started: false,
            expected: false,
        }
    }
}

impl OpenDraftApp {
    pub(super) fn image_adjust_window(&mut self, ctx: &egui::Context) {
        let wanted = self
            .state
            .waiting()
            .filter(|ask| ask.wants == Wants::ImageAdjustDialog)
            .map(|ask| ask.image_adjust.clone());
        let Some(start) = wanted else {
            self.state.command_dialogs.image_adjust = None;
            return;
        };
        if self.state.command_dialogs.image_adjust.is_none() {
            self.state.command_dialogs.image_adjust = start.map(|draft| Adjusting::new(*draft));
        }
        let Some(mut dialog) = self.state.command_dialogs.image_adjust.take() else {
            return;
        };
        if !dialog.started {
            dialog.started = true;
            let host = self.state.xref_host_dir().map(PathBuf::from);
            if let Ok(file) = opendraft_files::resolve(&dialog.draft.file, host.as_deref()) {
                let small = opendraft_raster::probe(&file)
                    .is_ok_and(|p| u64::from(p.width) * u64::from(p.height) <= PREVIEW_MAX_PIXELS);
                if small {
                    dialog.expected = true;
                    dialog.preview.start(ctx, file);
                }
            }
        }
        let draft = &dialog.draft;
        dialog.preview.update(ctx, draft.brightness, draft.contrast);
        let fade = draft.fade;
        let theme = &self.theme;
        let (mut open, mut accepted, mut cancel) = (true, false, false);

        widgets::dialog(ctx, theme, &t!("Image Adjust"), &mut open, WIDTH, |ui| {
            let room = egui::vec2(ui.available_width(), 150.0);
            dialog.preview.paint(ui, room, dialog.expected, fade);
            ui.add_space(8.0);
            ui.spacing_mut().slider_width = 220.0;
            egui::Grid::new("image_adjust_levels")
                .num_columns(2)
                .spacing([8.0, 8.0])
                .show(ui, |ui| {
                    ui.label(t!("Brightness:"));
                    ui.add(egui::Slider::new(&mut dialog.draft.brightness, 0..=100));
                    ui.end_row();
                    ui.label(t!("Contrast:"));
                    ui.add(egui::Slider::new(&mut dialog.draft.contrast, 0..=100));
                    ui.end_row();
                    ui.label(t!("Fade:"));
                    ui.add(egui::Slider::new(&mut dialog.draft.fade, 0..=100));
                    ui.end_row();
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!dialog.draft.is_neutral(), |ui| {
                    if widgets::secondary_button(ui, theme, &t!("Reset")).clicked() {
                        dialog.draft.brightness = NEUTRAL;
                        dialog.draft.contrast = NEUTRAL;
                        dialog.draft.fade = 0;
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                        accepted = true;
                    }
                    cancel = widgets::secondary_button(ui, theme, &t!("Cancel")).clicked();
                });
            });
        });

        if accepted && dialog.draft.problem().is_none() {
            self.state.command_dialogs.image_adjust = None;
            self.state.reply(Reply::ImageAdjust(Box::new(dialog.draft)));
        } else if cancel || !open {
            self.state.command_dialogs.image_adjust = None;
            self.state.cancel_command();
        } else {
            self.state.command_dialogs.image_adjust = Some(dialog);
        }
    }
}
