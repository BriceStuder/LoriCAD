//! The in-place editor's right-click menu: the spelling suggestions for a
//! misspelt word under the caret, then Insert Field, the same as Ctrl+F
//! (the only way to it in single-line text, whose editor has no toolbar).

use eframe::egui;
use rust_i18n::t;

use super::spelling::{self, Aids};
use super::state::MTextEditor;

/// Opens the menu on a right click over the text, when it has something to
/// offer (a table cell holds no field, so it may have nothing).
pub(super) fn show(
    response: &egui::Response,
    ctx: &egui::Context,
    editor: &mut MTextEditor,
    aids: &Aids<'_>,
    now: f64,
) {
    spelling::remember(response, ctx, editor, aids);
    let spelt = spelling::has_target(ctx, aids);
    if !spelt && !editor.takes_fields() {
        return;
    }
    response.context_menu(|ui| {
        spelling::items(ui, ctx, editor, aids, now);
        if editor.takes_fields() {
            if spelt {
                ui.separator();
            }
            if ui.button(t!("Insert Field...")).clicked() {
                editor.field_dialog = true;
                ui.close();
            }
        }
    });
}
