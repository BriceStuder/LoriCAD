//! The status bar items plugins keep (`plugin.status_set`): drawn at the right
//! of the status bar, after the object count. A click runs the item's command,
//! or tells the plugin `status.clicked`.

use eframe::egui;
use serde_json::json;

use super::LoriCADApp;

impl LoriCADApp {
    /// Draw the items, right to left, each after a separator. Returns the
    /// command of an item that was clicked.
    pub(super) fn plugin_status_items(&self, ui: &mut egui::Ui) -> Option<String> {
        let mut clicked = None;
        for item in self.state.automation.plugin_hub.status_items().iter().rev() {
            if item.text.is_empty() {
                continue;
            }
            ui.separator();
            let label = egui::Label::new(
                egui::RichText::new(&item.text).color(self.theme.colors.text_weak),
            )
            .sense(egui::Sense::click());
            let mut response = ui.add(label);
            if !item.tooltip.is_empty() {
                response = response.on_hover_text(&item.tooltip);
            }
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                match &item.command {
                    Some(command) => clicked = Some(command.clone()),
                    None => item
                        .port
                        .publish("status.clicked", &json!({ "item": item.id })),
                }
            }
        }
        clicked
    }
}
