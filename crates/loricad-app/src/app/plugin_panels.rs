//! The Plugin Panels dock tab: the panels running plugins put up, one section
//! each. A plugin describes the items; the app draws them, keeps what the user
//! types or chooses, and tells the plugin (`panel.clicked`, `panel.changed`).

use eframe::egui;
use loricad_api::plugin_ops::PanelItem;
use loricad_ui::Theme;
use serde_json::{json, Value};

use super::panels::PanelViewer;
use crate::dock::{LayoutRequest, PanelTab, PluginTab};
use crate::plugins::{Hub, PanelState};

impl PanelViewer<'_> {
    pub(super) fn plugin_panels(&mut self, ui: &mut egui::Ui) {
        let hub = std::sync::Arc::clone(&self.state.automation.plugin_hub);
        let panels = hub.panels();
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
        for panel in panels.iter().filter(|p| !p.tab && !p.window) {
            let header = format!("{} · {}", panel.port.name, panel.title);
            egui::CollapsingHeader::new(header)
                .id_salt((&panel.port.id, &panel.id))
                .default_open(true)
                .show(ui, |ui| {
                    for item in &panel.items {
                        draw(ui, self.theme, &hub, panel, item);
                    }
                });
        }
        // A panel with a tab or a window of its own can be brought back here after it is closed.
        for panel in panels.iter().filter(|p| p.tab || p.window) {
            ui.horizontal(|ui| {
                ui.label(format!("{} · {}", panel.port.name, panel.title));
                if loricad_ui::widgets::secondary_button(ui, self.theme, &rust_i18n::t!("Show"))
                    .clicked()
                {
                    if panel.window {
                        hub.panel_show(&panel.port, &panel.id);
                    } else {
                        let tab = PluginTab::new(&panel.port.id, &panel.id);
                        self.state.layout_request =
                            Some(LayoutRequest::Show(PanelTab::Plugin(tab)));
                    }
                }
            });
        }
    }

    /// The title of a plugin's own tab: the panel's, or its id while the plugin
    /// is not running.
    pub(super) fn plugin_tab_title(&self, tab: PluginTab) -> String {
        match self
            .state
            .automation
            .plugin_hub
            .panel(tab.plugin, tab.panel)
        {
            Some(panel) => panel.title,
            None => tab.panel.to_string(),
        }
    }

    /// A plugin panel that has a tab of its own: the same items, with no header.
    pub(super) fn plugin_tab(&mut self, ui: &mut egui::Ui, tab: PluginTab) {
        let hub = std::sync::Arc::clone(&self.state.automation.plugin_hub);
        let Some(panel) = hub.panel(tab.plugin, tab.panel) else {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(rust_i18n::t!("This plugin is not running."))
                    .color(self.theme.colors.text_weak),
            );
            return;
        };
        for item in &panel.items {
            draw(ui, self.theme, &hub, &panel, item);
        }
    }
}

/// Draw one item. A control reports to the plugin when the user is done with it.
pub(super) fn draw(
    ui: &mut egui::Ui,
    theme: &Theme,
    hub: &Hub,
    panel: &PanelState,
    item: &PanelItem,
) {
    let weak = theme.colors.text_weak;
    let report =
        |control: &str, value: Value| hub.panel_edit(&panel.port, &panel.id, control, &value);
    // Where a control keeps what is half typed or half dragged.
    let key =
        |control: &str| egui::Id::unique(("plugin_control", &panel.port.id, &panel.id, control));
    match item {
        PanelItem::Heading { text } => {
            ui.label(egui::RichText::new(text).strong());
        }
        PanelItem::Text { text } => {
            ui.label(text);
        }
        PanelItem::Separator => {
            ui.separator();
        }
        PanelItem::Button { id, label } => {
            if loricad_ui::widgets::secondary_button(ui, theme, label).clicked() {
                panel
                    .port
                    .publish("panel.clicked", &json!({ "panel": panel.id, "button": id }));
            }
        }
        PanelItem::Value { label, text } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(label).color(weak));
                ui.label(text);
            });
        }
        PanelItem::Progress { label, fraction } => {
            let bar = egui::ProgressBar::new(fraction.clamp(0.0, 1.0) as f32);
            ui.add(if label.is_empty() {
                bar
            } else {
                bar.text(label)
            });
        }
        PanelItem::Checkbox { id, label, value } => {
            let mut now = *value;
            if ui.checkbox(&mut now, label).changed() {
                report(id, json!(now));
            }
        }
        PanelItem::TextInput { id, label, value } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(label).color(weak));
                let field = key(id);
                let mut text = if ui.memory(|m| m.has_focus(field)) {
                    ui.data_mut(|d| d.get_temp::<String>(field))
                        .unwrap_or_else(|| value.clone())
                } else {
                    value.clone()
                };
                let response = ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .id(field)
                        .desired_width(f32::INFINITY),
                );
                if response.changed() {
                    ui.data_mut(|d| d.insert_temp(field, text.clone()));
                }
                if response.lost_focus() {
                    ui.data_mut(|d| d.remove_temp::<String>(field));
                    let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if !cancelled && text != *value {
                        report(id, json!(text));
                    }
                }
            });
        }
        PanelItem::Number {
            id,
            label,
            value,
            min,
            max,
        } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(label).color(weak));
                let field = key(id);
                let mut now = ui.data_mut(|d| d.get_temp::<f64>(field)).unwrap_or(*value);
                let range = min.unwrap_or(f64::MIN)..=max.unwrap_or(f64::MAX);
                let response = ui.add(egui::DragValue::new(&mut now).range(range));
                finish(ui, &response, field, now, *value, |v| report(id, json!(v)));
            });
        }
        PanelItem::Slider {
            id,
            label,
            value,
            min,
            max,
        } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(label).color(weak));
                let field = key(id);
                let mut now = ui.data_mut(|d| d.get_temp::<f64>(field)).unwrap_or(*value);
                let response = ui.add(egui::Slider::new(&mut now, *min..=*max));
                finish(ui, &response, field, now, *value, |v| report(id, json!(v)));
            });
        }
        PanelItem::Dropdown {
            id,
            label,
            options,
            value,
        } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(label).color(weak));
                egui::ComboBox::from_id_salt(key(id))
                    .selected_text(value)
                    .show_ui(ui, |ui| {
                        for option in options {
                            if ui.selectable_label(option == value, option).clicked()
                                && option != value
                            {
                                report(id, json!(option));
                            }
                        }
                    });
            });
        }
        PanelItem::Row { items } => {
            ui.horizontal(|ui| {
                for item in items {
                    draw(ui, theme, hub, panel, item);
                }
            });
        }
    }
}

/// A number control (typed or dragged) tells the plugin once, when the drag or
/// the edit ends, not for every step on the way.
fn finish(
    ui: &egui::Ui,
    response: &egui::Response,
    field: egui::Id,
    now: f64,
    shown: f64,
    report: impl FnOnce(f64),
) {
    if response.changed() {
        ui.data_mut(|d| d.insert_temp(field, now));
    }
    let done = response.drag_stopped()
        || response.lost_focus()
        || (response.changed() && !response.dragged() && !response.has_focus());
    if done {
        ui.data_mut(|d| d.remove_temp::<f64>(field));
        if now != shown {
            report(now);
        }
    }
}
