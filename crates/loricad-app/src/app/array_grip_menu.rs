//! Draws the menu of a hovered array grip (see `array_grip_menu.rs`): it opens
//! beside the pointer after a short hover and closes when the pointer leaves
//! both the grip and the menu, on a pick, or on a click elsewhere.

use eframe::egui;
use loricad_core::array_grip::GripAction;
use loricad_core::array_props::ArrayProp;
use loricad_ui::i18n::tr;
use loricad_ui::key;

use super::LoriCADApp;
use crate::array_grip_menu::DWELL;

fn label(action: GripAction, polar: bool) -> &'static str {
    match action {
        GripAction::Stretch => key!("Stretch"),
        GripAction::Specify(ArrayProp::Columns) => key!("Specify number of columns"),
        GripAction::Specify(ArrayProp::Rows) => key!("Specify number of rows"),
        GripAction::Specify(ArrayProp::Items) => key!("Specify number of items"),
        GripAction::Specify(ArrayProp::Between) if polar => key!("Specify angle between items"),
        GripAction::Specify(ArrayProp::Between) => key!("Specify distance between items"),
        GripAction::Specify(_) => key!("Specify distance"),
    }
}

impl LoriCADApp {
    pub(super) fn array_grip_menu(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let pointer = ctx.pointer_latest_pos();
        let running = self.state.command_running();
        let pressing = ctx.input(|i| i.pointer.primary_down());
        let hovered = self
            .state
            .hovered_array_grip()
            .filter(|_| !running && !pressing);
        let menu = &mut self.state.pointer.array_menu;
        menu.hover = match (hovered, menu.hover) {
            (Some(hit), Some((was, since))) if hit == was => Some((hit, since)),
            (Some(hit), _) => Some((hit, now)),
            (None, _) => None,
        };
        if let (None, Some((hit, since)), Some(at)) = (menu.open, menu.hover, pointer) {
            if now - since >= DWELL && !self.state.array_grip_actions(hit).is_empty() {
                self.state.pointer.array_menu.open = Some((hit, (at.x + 12.0, at.y + 8.0)));
            } else if now - since < DWELL {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let Some((hit, (x, y))) = self.state.pointer.array_menu.open else {
            return;
        };
        let actions = self.state.array_grip_actions(hit);
        // Pressing an entry must not close the menu before it is clicked.
        if actions.is_empty() || running {
            self.state.pointer.array_menu.open = None;
            return;
        }
        let polar =
            self.state.array_tab_kind() == Some(loricad_core::array_props::ArrayKind::Polar);
        let mut chosen = None;
        let area = egui::Area::new(egui::Id::unique("array_grip_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(190.0);
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                        for (i, action) in actions.iter().enumerate() {
                            // The first is what a press on the grip does.
                            let text = egui::RichText::new(tr(label(*action, polar)));
                            let text = if i == 0 { text.strong() } else { text };
                            if ui.selectable_label(false, text).clicked() {
                                chosen = Some(*action);
                            }
                        }
                    });
                });
            });
        let inside = pointer.is_some_and(|p| area.response.rect.expand(6.0).contains(p));
        let on_grip = self.state.hovered_array_grip() == Some(hit);
        if let Some(action) = chosen {
            self.state.pointer.array_menu.open = None;
            self.state.array_grip_action(hit, action);
        } else if !inside && !on_grip {
            self.state.pointer.array_menu.open = None;
        }
    }
}
