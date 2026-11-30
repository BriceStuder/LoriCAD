//! The Edit Attributes dialog INSERT opens once a block with attributes is
//! placed (`ATTDIA` 1): the block's name, then the attribute values form
//! (`attribute_form.rs`). OK (or Enter in a field) inserts with what was
//! typed; Cancel (or Esc, or the close button) still inserts, with the
//! defaults, since the block is already placed.

use eframe::egui;
use opendraft_commands::{Reply, Wants};
use opendraft_ui::widgets;
use rust_i18n::t;

use super::OpenDraftApp;
use crate::attribute_form::Form;

/// The narrowest the dialog gets; it widens for long prompts.
const WIDTH: f32 = 460.0;
/// The dialog's frame round its body, on both sides.
const FRAME: f32 = 32.0;

impl OpenDraftApp {
    pub(super) fn attribute_values_window(&mut self, ctx: &egui::Context) {
        let wanted = self
            .state
            .waiting()
            .filter(|ask| ask.wants == Wants::AttributeValuesDialog)
            .map(|ask| ask.attribute_values.clone());
        let Some(start) = wanted else {
            self.state.command_dialogs.values = None;
            return;
        };
        if self.state.command_dialogs.values.is_none() {
            self.state.command_dialogs.values = start.map(|d| Form::new(*d));
        }
        let Some(mut form) = self.state.command_dialogs.values.take() else {
            return;
        };
        let (mut open, mut accepted) = (true, None);
        let theme = &self.theme;
        let document = self.state.session().document();
        let title = opendraft_ui::i18n::tr("Edit Attributes");
        let width = WIDTH.max(form.width_wanted(ctx) + FRAME);
        widgets::dialog(ctx, theme, &title, &mut open, width, |ui| {
            ui.label(t!("Block name: %{name}", name = form.draft.block.name));
            ui.add_space(8.0);
            if form.show(ui, theme, document).submitted {
                accepted = Some(true);
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                        accepted = Some(false);
                    }
                    if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                        accepted = Some(true);
                    }
                });
            });
        });
        let accepted = accepted.or((!open).then_some(false));
        match accepted {
            Some(ok) => self
                .state
                .reply(Reply::AttributeValues(Box::new(form.draft), ok)),
            None => self.state.command_dialogs.values = Some(form),
        }
    }
}
