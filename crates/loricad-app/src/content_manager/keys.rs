//! Ctrl+A in the window. The window is modeless, so the same keys select the
//! drawing's objects too: they go to whichever was clicked last, the window
//! having them when it opens.

use eframe::egui;

use super::Window;

impl Window {
    /// Takes Ctrl+A when the window has the keys: the items shown are chosen
    /// when it is next drawn. Called before the drawing's shortcuts, and not
    /// while text is being typed.
    pub fn take_select_all(&mut self, ctx: &egui::Context) -> bool {
        let mine = self.open && self.has_keys;
        self.all_asked =
            mine && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A));
        self.all_asked
    }

    /// Notes whether the last click was in the window, drawn on `layer`. One
    /// on a menu changes nothing: the menu belongs to what it was opened on.
    pub(super) fn note_click(&mut self, ctx: &egui::Context, layer: egui::LayerId) {
        let pressed = ctx.input(|i| {
            let at = i.pointer.interact_pos();
            at.filter(|_| i.pointer.any_pressed())
        });
        let Some(at) = pressed else { return };
        let hit = ctx.layer_id_at(at);
        if hit.is_none_or(|l| l.order != egui::Order::Foreground) {
            self.has_keys = hit == Some(layer);
        }
    }
}
