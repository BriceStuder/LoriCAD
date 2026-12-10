//! The Angle box's drawn controls in the Units dialog: the two buttons for
//! the direction angles turn in, and the compass that shows where angle 0
//! points, with an X+ Y+ X- Y- button for each axis.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Sense, Stroke, StrokeKind, Vec2};
use loricad_ui::Theme;
use rust_i18n::t;

use crate::units_pick::{axis, AXES};

/// The compass is this many points square.
const SIDE: f32 = 128.0;
/// How far an axis button's centre is from the compass's.
const REACH: f32 = 48.0;
const BUTTON_RADIUS: f32 = 14.0;
const LABELS: [&str; 4] = ["X+", "Y+", "X-", "Y-"];
const TURN_BUTTON: Vec2 = Vec2::new(36.0, 28.0);

/// Counter-clockwise and clockwise, side by side; the lit one is the
/// direction angles turn in.
pub(super) fn turn_buttons(ui: &mut egui::Ui, theme: &Theme, clockwise: &mut bool) {
    ui.horizontal(|ui| {
        for (cw, tip) in [(false, t!("Counter-clockwise")), (true, t!("Clockwise"))] {
            if turn_button(ui, theme, cw, *clockwise == cw)
                .on_hover_text(tip)
                .clicked()
            {
                *clockwise = cw;
            }
        }
    });
}

/// One turn button: a frame, lit when chosen, round an arrow going round.
fn turn_button(ui: &mut egui::Ui, theme: &Theme, cw: bool, chosen: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(TURN_BUTTON, Sense::click());
    let c = &theme.colors;
    let painter = ui.painter_at(rect);
    let (fill, line) = if chosen {
        (c.accent, c.text_on_accent)
    } else if response.hovered() {
        (c.hover, c.text)
    } else {
        (Color32::TRANSPARENT, c.text)
    };
    let radius = f32::from(theme.radius);
    painter.rect_filled(rect, radius, fill);
    if !chosen {
        let edge = if response.hovered() {
            c.border_strong
        } else {
            c.border
        };
        painter.rect_stroke(rect, radius, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
    }
    arrow_round(&painter, rect.center(), 7.0, cw, Stroke::new(1.6_f32, line));
    response
}

/// Three quarters of a circle with an arrowhead at its end, going round
/// clockwise or counter-clockwise on the screen.
fn arrow_round(painter: &egui::Painter, centre: Pos2, radius: f32, cw: bool, stroke: Stroke) {
    let sign = if cw { -1.0 } else { 1.0 };
    // The gap is at the bottom, the arrowhead at the top going round.
    let start: f32 = if cw { 300.0 } else { 240.0 };
    let at = |degrees: f32| {
        let a = degrees.to_radians();
        centre + Vec2::new(a.cos(), -a.sin()) * radius
    };
    let points: Vec<Pos2> = (0..=24)
        .map(|i| at(start + sign * 270.0 * i as f32 / 24.0))
        .collect();
    let end_angle = (start + sign * 270.0).to_radians();
    let tip = at(start + sign * 270.0);
    // The way the arc is going at its end, on the screen (y down).
    let ahead = Vec2::new(-end_angle.sin(), -end_angle.cos()) * sign;
    let side = Vec2::new(-ahead.y, ahead.x);
    let head = [
        tip + ahead * 3.5,
        tip - ahead * 1.5 + side * 3.5,
        tip - ahead * 1.5 - side * 3.5,
    ];
    painter.add(egui::Shape::line(points, stroke));
    painter.add(egui::Shape::convex_polygon(
        head.to_vec(),
        stroke.color,
        Stroke::NONE,
    ));
}

/// The compass: a needle toward angle 0 and a button for each axis. A click
/// on an axis points angle 0 there and unticks the custom angle; the lit
/// button is the axis angle 0 points to, unless the angle is custom.
pub(super) fn compass(ui: &mut egui::Ui, theme: &Theme, base_angle: &mut f64, custom: &mut bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(SIDE), Sense::hover());
    let c = &theme.colors;
    let painter = ui.painter_at(rect);
    let centre = rect.center();
    let toward = |angle: f64, length: f32| {
        let a = angle as f32;
        centre + Vec2::new(a.cos(), -a.sin()) * length
    };
    painter.circle_stroke(
        centre,
        REACH - BUTTON_RADIUS - 4.0,
        Stroke::new(1.0_f32, c.border),
    );
    for a in AXES {
        painter.line_segment(
            [centre, toward(a, REACH - BUTTON_RADIUS)],
            Stroke::new(1.0_f32, c.border),
        );
    }
    let needle = Stroke::new(3.0_f32, c.accent);
    painter.line_segment(
        [centre, toward(*base_angle, REACH - BUTTON_RADIUS - 2.0)],
        needle,
    );
    painter.circle_filled(centre, 3.5, c.accent);
    let lit = if *custom { None } else { axis(*base_angle) };
    for (i, (a, label)) in AXES.iter().zip(LABELS).enumerate() {
        let at = toward(*a, REACH);
        let spot = egui::Rect::from_center_size(at, Vec2::splat(BUTTON_RADIUS * 2.0));
        let response = ui.interact(
            spot,
            ui.make_persistent_id(("units_axis", i)),
            Sense::click(),
        );
        let (fill, edge, text) = if lit == Some(i) {
            (c.accent, c.accent, c.text_on_accent)
        } else if response.hovered() {
            (c.hover, c.border_strong, c.text)
        } else {
            (c.input_bg, c.border, c.text)
        };
        painter.circle(at, BUTTON_RADIUS, fill, Stroke::new(1.0_f32, edge));
        let font = FontId::proportional(theme.font_size_body - 1.0);
        painter.text(at, Align2::CENTER_CENTER, label, font, text);
        if response.clicked() {
            *base_angle = *a;
            *custom = false;
        }
    }
}
