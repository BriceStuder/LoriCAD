//! The form a running plugin command opens (`plugin.form`): a dialog the
//! plugin describes and the app draws. The command waits for a button (or Esc)
//! and the plugin is told the button and every value.

use eframe::egui;
use loricad_api::plugin_ops::PanelItem;
use loricad_ui::i18n::tr;
use loricad_ui::widgets::{dialog, primary_button, secondary_button};
use loricad_ui::Theme;

use super::LoriCADApp;
use crate::plugins::form::FormAnswer;

const WIDTH: f32 = 380.0;

impl LoriCADApp {
    pub(super) fn plugin_form_window(&mut self, ctx: &egui::Context) {
        let Some((port, view)) = self.state.automation.plugin_hub.open_form() else {
            self.plugin_form = None;
            return;
        };
        if self.plugin_form.as_ref().map(|(serial, _)| *serial) != Some(view.serial) {
            self.plugin_form = Some((view.serial, view.items.clone()));
        }
        let Some((_, items)) = self.plugin_form.as_mut() else {
            return;
        };
        let mut open = true;
        let mut pressed = None;
        let last = view.buttons.len().saturating_sub(1);
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let theme = &self.theme;
        dialog(ctx, theme, &view.title, &mut open, WIDTH, |ui| {
            ui.label(egui::RichText::new(&port.name).color(theme.colors.text_weak));
            ui.add_space(4.0);
            for item in items.iter_mut() {
                draw(ui, theme, &port.id, item);
            }
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (i, label) in view.buttons.iter().enumerate().rev() {
                    let label = tr(label);
                    let clicked = if i == last {
                        primary_button(ui, theme, &label).clicked()
                    } else {
                        secondary_button(ui, theme, &label).clicked()
                    };
                    if clicked {
                        pressed = Some(i);
                    }
                }
            });
        });
        // Enter takes the default button, unless it was typed in a text field.
        if enter && pressed.is_none() && !ctx.egui_wants_keyboard_input() {
            pressed = Some(last);
        }
        let button = match pressed {
            Some(i) => Some(i),
            None if !open => None,
            None => return,
        };
        if let Some((serial, items)) = self.plugin_form.take() {
            port.form.answer(serial, FormAnswer { button, items });
        }
    }
}

/// Draw one item, changing it as the user does.
fn draw(ui: &mut egui::Ui, theme: &Theme, plugin: &str, item: &mut PanelItem) {
    let weak = theme.colors.text_weak;
    let salt = |id: &str| egui::Id::unique(("plugin_form", plugin, id));
    match item {
        PanelItem::Heading { text } => {
            ui.label(egui::RichText::new(&*text).strong());
        }
        PanelItem::Text { text } => {
            ui.label(&*text);
        }
        PanelItem::Separator => {
            ui.separator();
        }
        // A form has its own buttons; the check refuses these.
        PanelItem::Button { .. } => {}
        PanelItem::Value { label, text } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&*label).color(weak));
                ui.label(&*text);
            });
        }
        PanelItem::Progress { label, fraction } => {
            let bar = egui::ProgressBar::new(fraction.clamp(0.0, 1.0) as f32);
            ui.add(if label.is_empty() {
                bar
            } else {
                bar.text(&*label)
            });
        }
        PanelItem::Checkbox { label, value, .. } => {
            ui.checkbox(value, &*label);
        }
        PanelItem::TextInput { id, label, value } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&*label).color(weak));
                ui.add(
                    egui::TextEdit::singleline(value)
                        .id(salt(id))
                        .desired_width(f32::INFINITY),
                );
            });
        }
        PanelItem::Number {
            label,
            value,
            min,
            max,
            ..
        } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&*label).color(weak));
                let range = min.unwrap_or(f64::MIN)..=max.unwrap_or(f64::MAX);
                ui.add(egui::DragValue::new(value).range(range));
            });
        }
        PanelItem::Slider {
            label,
            value,
            min,
            max,
            ..
        } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&*label).color(weak));
                ui.add(egui::Slider::new(value, *min..=*max));
            });
        }
        PanelItem::Dropdown {
            id,
            label,
            options,
            value,
        } => {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&*label).color(weak));
                egui::ComboBox::from_id_salt(salt(id))
                    .selected_text(value.as_str())
                    .show_ui(ui, |ui| {
                        for option in options.iter() {
                            if ui.selectable_label(option == value, option).clicked() {
                                value.clone_from(option);
                            }
                        }
                    });
            });
        }
        PanelItem::Row { items } => {
            ui.horizontal(|ui| {
                for item in items.iter_mut() {
                    draw(ui, theme, plugin, item);
                }
            });
        }
    }
}
