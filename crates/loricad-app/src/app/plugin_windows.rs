//! The panels plugins asked to have as windows (`set_panel(..., window=True)`):
//! floating over the drawing, moved and closed by the user, and no hindrance
//! to anything else. The items are drawn as in the Plugin Panels tab.

use eframe::egui;
use loricad_ui::widgets::dialog;

use super::plugin_panels::draw;
use super::LoriCADApp;

const WIDTH: f32 = 300.0;

impl LoriCADApp {
    pub(super) fn plugin_windows(&mut self, ctx: &egui::Context) {
        let hub = std::sync::Arc::clone(&self.state.automation.plugin_hub);
        // These stay inside the main window even where dialogs pop out: a window of
        // its own would take the keyboard from the command line, and a window that is
        // no hindrance must not.
        loricad_ui::widgets::set_dialogs_in_windows(ctx, false);
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        for panel in hub.panels().iter().filter(|p| p.window && p.open) {
            // The plugin's name keeps two plugins' windows of one title apart.
            let title = format!("{}: {}", panel.port.name, panel.title);
            let mut open = true;
            dialog(ctx, &self.theme, &title, &mut open, WIDTH, |ui| {
                for item in &panel.items {
                    draw(ui, &self.theme, &hub, panel, item);
                }
            });
            // Esc cancels commands; it must not also close a window that gets in
            // nobody's way, so only the close button does.
            if !open && !escape {
                hub.panel_close(&panel.port, &panel.id);
            }
        }
        loricad_ui::widgets::set_dialogs_in_windows(
            ctx,
            crate::session::pops_out(self.state.settings.popout_windows),
        );
    }
}
