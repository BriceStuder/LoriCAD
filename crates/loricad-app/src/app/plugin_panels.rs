//! The Plugin Panels dock tab: the panels running plugins put up, one section
//! each. A plugin describes lines of text and buttons; the app draws them, and
//! tells the plugin which button was pressed.

use eframe::egui;
use loricad_api::plugin_ops::PanelItem;
use serde_json::json;

use super::panels::PanelViewer;

impl PanelViewer<'_> {
    pub(super) fn plugin_panels(&mut self, ui: &mut egui::Ui) {
        let panels = self.state.automation.plugin_hub.panels();
        if panels.is_empty() {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(rust_i18n::t!(
                    "No plugin has a panel. A plugin puts one here when it starts."
                ))
                .color(self.theme.colors.text_weak),
            );
            return;
        }
        for panel in &panels {
            let header = format!("{} · {}", panel.port.name, panel.title);
            egui::CollapsingHeader::new(header)
                .id_salt((&panel.port.id, &panel.id))
                .default_open(true)
                .show(ui, |ui| {
                    for item in &panel.items {
                        match item {
                            PanelItem::Heading { text } => {
                                ui.label(egui::RichText::new(text).strong());
                            }
                            PanelItem::Text { text } => {
                                ui.label(text);
                            }
                            PanelItem::Button { id, label } => {
                                if loricad_ui::widgets::secondary_button(ui, self.theme, label)
                                    .clicked()
                                {
                                    panel.port.publish(
                                        "panel.clicked",
                                        &json!({ "panel": panel.id, "button": id }),
                                    );
                                }
                            }
                            PanelItem::Separator => {
                                ui.separator();
                            }
                        }
                    }
                });
        }
    }
}
