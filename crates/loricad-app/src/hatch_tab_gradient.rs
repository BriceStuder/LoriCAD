//! The gradient parts of the Hatch Creation tab: the pictures of the nine
//! gradients in the gallery, drawn in the colours, angle and centring the
//! next hatch will have, and the Properties slot while a gradient is the
//! fill: the two colours (or one and a tint), the angle and Centered.

use eframe::egui::{self, pos2, vec2, Color32, Id, Mesh, Painter, Rect, Ui};
use loricad_core::hatch::Shade;
use loricad_core::{Color, Point};
use loricad_ui::Theme;
use rust_i18n::t;

use crate::colour_ui::{self, Pick};
use crate::hatch_gradient::{color_rgb, GradientMemory};
use crate::hatch_tab::HatchTabEdit;
use crate::hatch_tab_ui::{check, label, row_rect, LABEL_W};

/// Vertices along a side of a picture's mesh: enough for the curved kinds,
/// which the mesh blends straight between them.
const STEPS: usize = 16;

/// Paint gradient `kind`, with the other settings of `memory`, into `rect`.
pub fn paint(painter: &Painter, rect: Rect, kind: usize, memory: &GradientMemory) {
    let gradient = GradientMemory {
        kind,
        ..memory.clone()
    }
    .gradient(memory.angle);
    let square = vec![
        Point::new(0.0, 0.0),
        Point::new(1.0, 0.0),
        Point::new(1.0, 1.0),
        Point::new(0.0, 1.0),
    ];
    let Some(shade) = Shade::new(&gradient, &[square]) else {
        return;
    };
    let mut mesh = Mesh::default();
    for j in 0..=STEPS {
        for i in 0..=STEPS {
            let (u, v) = (i as f64 / STEPS as f64, j as f64 / STEPS as f64);
            let [r, g, b] = shade.color_at(Point::new(u, v));
            let at = pos2(
                rect.left() + u as f32 * rect.width(),
                rect.bottom() - v as f32 * rect.height(),
            );
            mesh.colored_vertex(at, Color32::from_rgb(r, g, b));
        }
    }
    let row = STEPS as u32 + 1;
    for j in 0..STEPS as u32 {
        for i in 0..STEPS as u32 {
            let a = j * row + i;
            mesh.add_triangle(a, a + 1, a + row + 1);
            mesh.add_triangle(a, a + row + 1, a + row);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The Properties slot's first and third rows while a gradient is the fill:
/// the colours, then the tint (with one colour) and Centered. The second,
/// the angle, is the patterns' own.
pub fn properties(ui: &mut Ui, theme: &Theme, id: Id, g: &GradientMemory) -> Option<HatchTabEdit> {
    let area = ui.max_rect();
    let colors =
        |one: bool, colors: [[u8; 3]; 2], tint: f64| HatchTabEdit::Colors { one, colors, tint };
    let mut edit = None;
    label(ui, theme, 0, &t!("Colors"));
    let first = row_rect(area, 0, 0.0, area.width());
    let swatch = |ui: &mut Ui, left: f32, i: usize| {
        let place = Rect::from_min_size(pos2(left, first.center().y - 10.0), vec2(22.0, 20.0));
        let [r, gr, b] = g.colors[i];
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
        let rgb = Color::Rgb(r, gr, b);
        match colour_ui::swatch_button(&mut child, theme, id.with(("colour", i)), rgb, false) {
            Some(Pick::Color(c)) => Some(color_rgb(c)),
            _ => None,
        }
    };
    let left = first.left() + LABEL_W;
    if let Some(rgb) = swatch(ui, left, 0) {
        edit = Some(colors(g.one_color, [rgb, g.colors[1]], g.tint));
    }
    if !g.one_color {
        if let Some(rgb) = swatch(ui, left + 24.0, 1) {
            edit = Some(colors(false, [g.colors[0], rgb], g.tint));
        }
    }
    let mut one_color = g.one_color;
    let place = row_rect(area, 0, LABEL_W + 52.0, area.width() - LABEL_W - 52.0);
    if check(ui, place, &mut one_color, &t!("One color")) {
        edit = Some(colors(one_color, g.colors, g.tint));
    }
    let mut centered = g.centered;
    let centered_w = 72.0;
    if g.one_color {
        label(ui, theme, 2, &t!("Tint"));
        let width = area.width() - LABEL_W - centered_w - 4.0;
        let slider = row_rect(area, 2, LABEL_W, width);
        // While dragged the slider keeps its own value: HATCH takes it when
        // let go, not at every step.
        let held = id.with("tint");
        let mut tint = ui.data(|d| d.get_temp::<f64>(held)).unwrap_or(g.tint);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(slider));
        child.spacing_mut().slider_width = width;
        // The rail in the colour of a field's frame, which the ribbon's own
        // background would hide.
        child.visuals_mut().widgets.inactive.bg_fill = theme.colors.border_strong;
        let slider = egui::Slider::new(&mut tint, 0.0..=1.0)
            .show_value(false)
            .trailing_fill(true);
        let response = child.add(slider).on_hover_text(t!("Dark to light"));
        if response.drag_stopped() || (response.changed() && !response.dragged()) {
            edit = Some(colors(true, g.colors, tint));
        }
        if response.dragged() {
            ui.data_mut(|d| d.insert_temp(held, tint));
        } else {
            ui.data_mut(|d| d.remove::<f64>(held));
        }
    }
    let place = if g.one_color {
        row_rect(area, 2, area.width() - centered_w, centered_w)
    } else {
        row_rect(area, 2, 0.0, area.width())
    };
    if check(ui, place, &mut centered, &t!("Centered")) {
        edit = Some(HatchTabEdit::Centered(centered));
    }
    edit
}
