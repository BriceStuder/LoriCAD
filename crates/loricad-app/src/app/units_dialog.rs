//! The Units dialog (UNITS): length and angle format and precision, the
//! direction of angle 0 and the insertion units. It edits a draft copy of the
//! drawing's units; OK commits it as one undo step, Cancel / Escape / X drop it.
//!
//! The Point Style dialog (DDPTYPE) is here too: twenty pictures of how a
//! point can look and the size, absolute or a share of the screen, edited the
//! same way.

use eframe::egui::{self, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use loricad_core::{
    units::MAX_PRECISION, AngleFormat, Entity, InsertUnits, LengthFormat, Point, PointStyle, Units,
};
use loricad_ui::{widgets, Theme};

use super::{units_compass, LoriCADApp};
use loricad_ui::i18n::tr;
use rust_i18n::t;

const WIDTH: f32 = 430.0;

#[derive(Clone, Copy)]
enum Choice {
    Ok,
    Cancel,
    PickDirection,
}

impl LoriCADApp {
    /// The window opened by `format.units`.
    pub(super) fn units_window(&mut self, ctx: &egui::Context) {
        self.state.take_direction_pick();
        if self.state.command_dialogs.units_direction.picking.is_some() {
            // Hidden while the drawing asks for the direction of angle 0.
            return;
        }
        let Some(mut draft) = self.state.command_dialogs.units.take() else {
            return;
        };
        let mut custom = self.state.command_dialogs.units_direction.custom;
        let (mut open, mut choice) = (true, None);
        widgets::dialog(
            ctx,
            &self.theme,
            &t!("Drawing Units"),
            &mut open,
            WIDTH,
            |ui| {
                let theme = &self.theme;
                ui.columns(2, |columns| {
                    // Length, insertion scale and sample on the left, beside
                    // the taller Angle box.
                    let left = &mut columns[0];
                    length_box(left, theme, &mut draft);
                    left.add_space(6.0);
                    insertion_box(left, theme, &mut draft);
                    left.add_space(6.0);
                    widgets::group_box(left, theme, &t!("Sample Output"), |ui| {
                        for line in draft.sample_output() {
                            ui.label(line);
                        }
                    });
                    if angle_box(&mut columns[1], theme, &mut draft, &mut custom) {
                        choice = Some(Choice::PickDirection);
                    }
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                        choice = Some(Choice::Ok);
                    }
                    if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                        choice = Some(Choice::Cancel);
                    }
                });
            },
        );
        if !open {
            choice = Some(Choice::Cancel);
        }
        self.state.command_dialogs.units_direction.custom = custom;
        match choice {
            Some(Choice::Ok) => self.state.set_units(draft),
            Some(Choice::Cancel) => {}
            Some(Choice::PickDirection) => {
                self.state.command_dialogs.units = Some(draft);
                self.state.units_dialog_pick_direction();
            }
            None => self.state.command_dialogs.units = Some(draft),
        }
    }
}

fn length_box(ui: &mut egui::Ui, theme: &Theme, draft: &mut Units) {
    widgets::group_box(ui, theme, &t!("Length"), |ui| {
        let width = ui.available_width();
        widgets::field_label(ui, theme, &t!("Type:"));
        widgets::dropdown(
            ui,
            theme,
            "length_type",
            &tr(draft.length.label()),
            width,
            |ui| {
                for format in LengthFormat::ALL {
                    ui.selectable_value(&mut draft.length, format, tr(format.label()));
                }
            },
        );
        widgets::field_label(ui, theme, &t!("Precision:"));
        let current = Units::length_precision_label(draft.length, draft.length_precision);
        widgets::dropdown(ui, theme, "length_precision", &current, width, |ui| {
            for precision in 0..=MAX_PRECISION {
                let label = Units::length_precision_label(draft.length, precision);
                ui.selectable_value(&mut draft.length_precision, precision, label);
            }
        });
    });
}

/// The Angle box: format, precision, the direction angles turn in and where
/// angle 0 points. True when Pick was pressed.
fn angle_box(ui: &mut egui::Ui, theme: &Theme, draft: &mut Units, custom: &mut bool) -> bool {
    let mut pick = false;
    widgets::group_box(ui, theme, &t!("Angle"), |ui| {
        let width = ui.available_width();
        widgets::field_label(ui, theme, &t!("Type:"));
        widgets::dropdown(
            ui,
            theme,
            "angle_type",
            &tr(draft.angle.label()),
            width,
            |ui| {
                for format in AngleFormat::ALL {
                    ui.selectable_value(&mut draft.angle, format, tr(format.label()));
                }
            },
        );
        widgets::field_label(ui, theme, &t!("Precision:"));
        let current = Units::angle_precision_label(draft.angle, draft.angle_precision);
        widgets::dropdown(ui, theme, "angle_precision", &current, width, |ui| {
            for precision in 0..=MAX_PRECISION {
                let label = Units::angle_precision_label(draft.angle, precision);
                ui.selectable_value(&mut draft.angle_precision, precision, label);
            }
        });
        ui.add_space(4.0);
        units_compass::turn_buttons(ui, theme, &mut draft.clockwise);
        widgets::field_label(ui, theme, &t!("Angle 0 direction:"));
        ui.vertical_centered(|ui| {
            units_compass::compass(ui, theme, &mut draft.base_angle, custom);
        });
        ui.checkbox(custom, t!("Custom angle"));
        let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.add_enabled_ui(*custom, |ui| {
            ui.allocate_ui_with_layout(size, layout, |ui| {
                let tip = t!("Pick the direction with two points in the drawing");
                pick = widgets::secondary_button(ui, theme, &t!("Pick"))
                    .on_hover_text(tip)
                    .clicked();
                let mut degrees = draft.base_angle.to_degrees();
                let room = ui.available_width();
                widgets::number_field_width(ui, theme, &mut degrees, "\u{b0}", 1.0, room);
                draft.base_angle = degrees.rem_euclid(360.0).to_radians();
            });
        });
    });
    pick
}

fn insertion_box(ui: &mut egui::Ui, theme: &Theme, draft: &mut Units) {
    widgets::group_box(ui, theme, &t!("Insertion scale"), |ui| {
        widgets::field_label(ui, theme, &t!("Units to scale inserted content:"));
        let width = ui.available_width();
        widgets::dropdown(
            ui,
            theme,
            "insert_units",
            &tr(draft.insert.label()),
            width,
            |ui| {
                for unit in InsertUnits::all() {
                    ui.selectable_value(&mut draft.insert, unit, tr(unit.label()));
                }
            },
        );
    });
}

const POINT_WIDTH: f32 = 400.0;
const CELL: f32 = 54.0;
/// The pictures, left to right and top to bottom: each of the five shapes,
/// then with a circle, a square, and both.
const MODES: [[i32; 5]; 4] = [
    [0, 1, 2, 3, 4],
    [32, 33, 34, 35, 36],
    [64, 65, 66, 67, 68],
    [96, 97, 98, 99, 100],
];

impl LoriCADApp {
    /// The window opened by `format.point_style`.
    pub(super) fn point_style_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.state.command_dialogs.point_style.take() else {
            return;
        };
        let (mut open, mut ok, mut cancel) = (true, false, false);
        widgets::dialog(
            ctx,
            &self.theme,
            &t!("Point Style"),
            &mut open,
            POINT_WIDTH,
            |ui| {
                let theme = &self.theme;
                for row in MODES {
                    ui.horizontal(|ui| {
                        for mode in row {
                            if swatch(ui, theme, mode, draft.mode == mode).clicked() {
                                draft.mode = mode;
                            }
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    widgets::field_label(ui, theme, &t!("Point Size:"));
                    let suffix = if draft.relative { "%" } else { "" };
                    widgets::number_field(ui, theme, &mut draft.value, suffix, 0.5);
                });
                ui.radio_value(&mut draft.relative, true, t!("Set Size Relative to Screen"));
                ui.radio_value(&mut draft.relative, false, t!("Set Size in Absolute Units"));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ok = widgets::primary_button(ui, theme, &t!("OK")).clicked();
                    cancel = widgets::secondary_button(ui, theme, &t!("Cancel")).clicked();
                });
            },
        );
        if ok {
            self.state.set_point_style(draft.style());
        }
        if !(ok || cancel || !open) {
            self.state.command_dialogs.point_style = Some(draft);
        }
    }
}

/// One picture: the mode drawn in a frame, lit when it is the one chosen.
fn swatch(ui: &mut egui::Ui, theme: &Theme, mode: i32, chosen: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
    let c = &theme.colors;
    let line = if chosen { c.accent } else { c.text };
    let painter = ui.painter_at(rect);
    painter.rect_stroke(
        rect.shrink(1.0),
        2.0,
        Stroke::new(if chosen { 2.0_f32 } else { 1.0_f32 }, line),
        StrokeKind::Inside,
    );
    let size = f64::from(CELL) * 0.5;
    let style = PointStyle { mode, size };
    let marks = style.marks(Point::new(0.0, 0.0), size);
    let at = |p: Point| Pos2::new(rect.center().x + p.x as f32, rect.center().y - p.y as f32);
    let stroke = Stroke::new(1.5_f32, line);
    if marks.dot {
        painter.circle_filled(rect.center(), 2.0, line);
    }
    for shape in &marks.shapes {
        paint(&painter, &at, shape, stroke);
    }
    response.on_hover_text(format!("PDMODE {mode}"))
}

/// The lines, circle and square a point's mode is made of.
fn paint(painter: &egui::Painter, at: &dyn Fn(Point) -> Pos2, shape: &Entity, stroke: Stroke) {
    match shape {
        Entity::Line { start, end } => {
            painter.line_segment([at(*start), at(*end)], stroke);
        }
        Entity::Circle { center, radius } => {
            painter.circle_stroke(at(*center), *radius as f32, stroke);
        }
        Entity::Rectangle { min, max } => {
            let rect = Rect::from_two_pos(at(*min), at(*max));
            painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Middle);
        }
        _ => {}
    }
}
