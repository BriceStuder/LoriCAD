//! An on/off switch: a pill with a knob that slides, for a choice that takes
//! effect as a state (a plugin on or off) where a tick box would be easy to miss.

use egui::{CornerRadius, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo};

use crate::Theme;

/// Draw the switch and flip `on` when it is clicked. A switch that is not
/// `enabled` shows its state but cannot be changed.
pub fn switch(ui: &mut Ui, theme: &Theme, on: &mut bool, enabled: bool) -> Response {
    let size = egui::vec2(40.0, 22.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, *on, ""));
    if enabled {
        response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let c = &theme.colors;
    let slide = ui.ctx().animate_bool_responsive(response.id, *on);
    let track = match (enabled, *on) {
        (false, _) => c.raised,
        (true, true) => c.accent,
        (true, false) => c.raised_high,
    };
    let radius = CornerRadius::same((size.y / 2.0) as u8);
    ui.painter().rect_filled(rect, radius, track);
    if !*on {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0_f32, c.border_strong),
            StrokeKind::Inside,
        );
    }
    let inset = size.y / 2.0;
    let x = egui::lerp((rect.left() + inset)..=(rect.right() - inset), slide);
    let knob = if enabled { c.text } else { c.text_disabled };
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), inset - 3.0, knob);
    super::focus_ring(ui, theme, &response, rect);
    response
}
