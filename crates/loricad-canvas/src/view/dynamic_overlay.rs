//! The Block Editor's picture of a dynamic block's schema: each parameter
//! as a line with its name, each action's frame (a stretch) and name. It is
//! painted over the drawing and is no object: nothing snaps to it or plots
//! it, and it is gone with the editor. A click picks one (`schema_hit`), and
//! the picked one is drawn brighter. A filled square marks where an insert's
//! grip will sit (`DynamicParameter::grip_point`).

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind};
use loricad_core::block::{
    DynamicAction, DynamicActionKind, DynamicBlock, DynamicItem, DynamicParameter,
    DynamicParameterKind, Handle,
};
use loricad_core::{Document, Point};

use super::*;

/// Distinct from the grips and the selection, in both themes.
const SCHEMA: Color32 = Color32::from_rgb(214, 130, 40);
/// The one that is picked.
const PICKED: Color32 = Color32::from_rgb(255, 196, 96);
const TICK: f32 = 5.0;
/// The side of the square marking a parameter's grip.
const GRIP: f32 = 7.0;
/// The side of a handle of the picked item.
const HANDLE: f32 = 9.0;
/// Room a label of this many characters takes, for picking it.
const CHAR: f32 = 6.5;
const LABEL_HEIGHT: f32 = 14.0;
/// How much further than a drawing's pick radius a schema line is taken.
const EXTRA_PX: f32 = 3.0;

/// Which targets a click looks at: the small ones (a name, a grip marker)
/// come before the objects under the pointer, and the lines and frames after
/// them, so a parameter drawn along an edge does not hide the edge.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Targets {
    Marks,
    Lines,
}

/// Where a parameter is drawn, in screen points.
struct ParameterShape {
    line: Option<(Pos2, Pos2)>,
    ring: Option<(Pos2, f32)>,
    point: Option<Pos2>,
    label: Rect,
    grip: Option<Rect>,
}

/// Where an action is drawn, in screen points.
struct ActionShape {
    frame: Option<Rect>,
    label: Rect,
}

fn label_rect(anchor: Align2, at: Pos2, text: &str) -> Rect {
    let size = egui::vec2(CHAR * text.chars().count() as f32, LABEL_HEIGHT);
    anchor.anchor_size(at, size)
}

fn parameter_shape(p: &DynamicParameter, to_screen: &impl Fn(Point) -> Pos2) -> ParameterShape {
    let (start, end, ring, point) = match &p.kind {
        DynamicParameterKind::Linear { start, end, .. }
        | DynamicParameterKind::Flip {
            base: start, end, ..
        }
        | DynamicParameterKind::Polar {
            base: start, end, ..
        }
        | DynamicParameterKind::Xy {
            base: start, end, ..
        } => (*start, *end, None, None),
        DynamicParameterKind::Point { position }
        | DynamicParameterKind::Visibility { position, .. }
        | DynamicParameterKind::Lookup { position, .. } => {
            (*position, *position, None, Some(to_screen(*position)))
        }
        DynamicParameterKind::Rotation { base, radius, .. } => {
            let end = Point::new(base.x + radius, base.y);
            let centre = to_screen(*base);
            (
                *base,
                end,
                Some((centre, (to_screen(end) - centre).length())),
                None,
            )
        }
    };
    let (a, b) = (to_screen(start), to_screen(end));
    ParameterShape {
        line: point.is_none().then_some((a, b)),
        ring,
        point,
        label: label_rect(
            Align2::CENTER_BOTTOM,
            (a + b.to_vec2()) / 2.0 - egui::vec2(0.0, 4.0),
            &p.name,
        ),
        grip: p
            .grip_point(None)
            .map(|at| Rect::from_center_size(to_screen(at), egui::vec2(GRIP, GRIP))),
    }
}

fn action_shape(
    schema: &DynamicBlock,
    action: &DynamicAction,
    to_screen: &impl Fn(Point) -> Pos2,
    rect: Rect,
) -> ActionShape {
    let (frame, at) = match &action.kind {
        DynamicActionKind::Stretch { frame, .. } => {
            let frame = Rect::from_two_pos(to_screen(frame.min), to_screen(frame.max));
            (Some(frame), frame.left_top())
        }
        DynamicActionKind::Move { .. }
        | DynamicActionKind::Rotate { .. }
        | DynamicActionKind::Flip { .. }
        | DynamicActionKind::Scale { .. } => {
            let at = schema
                .parameter(action.parameter)
                .map_or(rect.center(), |p| {
                    let (DynamicParameterKind::Linear { start: at, .. }
                    | DynamicParameterKind::Rotation { base: at, .. }
                    | DynamicParameterKind::Flip { base: at, .. }
                    | DynamicParameterKind::Polar { base: at, .. }
                    | DynamicParameterKind::Xy { base: at, .. }
                    | DynamicParameterKind::Point { position: at }
                    | DynamicParameterKind::Visibility { position: at, .. }
                    | DynamicParameterKind::Lookup { position: at, .. }) = &p.kind;
                    to_screen(*at) + egui::vec2(0.0, 14.0)
                });
            (None, at)
        }
    };
    ActionShape {
        frame,
        label: label_rect(Align2::LEFT_BOTTOM, at, &action.name),
    }
}

/// The distance from `p` to the segment `a`-`b`.
fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let length_squared = ab.length_sq();
    let t = if length_squared > 0.0 {
        ((p - a).dot(ab) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + ab * t)).length()
}

impl View {
    /// Which parameter or action of the schema a click at `at` (drawing
    /// units) lands on, looking at `targets`. `None` outside the Block Editor
    /// or when it lands on none.
    pub(super) fn schema_hit(
        &self,
        document: &Document,
        rect: Rect,
        at: Point,
        targets: Targets,
    ) -> Option<DynamicItem> {
        let schema = document.block_editor_dynamic()?;
        let to_screen = |p| self.camera.world_to_screen(p, rect);
        let click = to_screen(at);
        let reach = self.sizes.pick as f32 + EXTRA_PX;
        // Later items are drawn over earlier ones, so they are asked first.
        let actions = schema.actions.iter().rev().filter_map(|a| {
            let shape = action_shape(schema, a, &to_screen, rect);
            let hit = match targets {
                Targets::Marks => shape.label.expand(2.0).contains(click),
                Targets::Lines => shape.frame.is_some_and(|f| {
                    let edges = [
                        (f.left_top(), f.right_top()),
                        (f.right_top(), f.right_bottom()),
                        (f.right_bottom(), f.left_bottom()),
                        (f.left_bottom(), f.left_top()),
                    ];
                    edges
                        .iter()
                        .any(|(p, q)| segment_distance(click, *p, *q) <= reach)
                }),
            };
            hit.then_some(DynamicItem::Action(a.id))
        });
        let parameters = schema.parameters.iter().rev().filter_map(|p| {
            let shape = parameter_shape(p, &to_screen);
            let hit = match targets {
                Targets::Marks => {
                    shape.label.expand(2.0).contains(click)
                        || shape.grip.is_some_and(|g| g.expand(2.0).contains(click))
                        || shape
                            .point
                            .is_some_and(|c| (click - c).length() <= TICK + 2.0)
                }
                Targets::Lines => {
                    shape
                        .line
                        .is_some_and(|(a, b)| segment_distance(click, a, b) <= reach)
                        || shape
                            .ring
                            .is_some_and(|(c, r)| ((click - c).length() - r).abs() <= reach)
                }
            };
            hit.then_some(DynamicItem::Parameter(p.id))
        });
        parameters.chain(actions).next()
    }

    /// The handle of the picked item a press at `at` takes, when the Block
    /// Editor is open: the points the item can be moved by.
    pub(super) fn schema_handle_at(
        &self,
        document: &Document,
        rect: Rect,
        at: Point,
    ) -> Option<(DynamicItem, Handle)> {
        let item = self.schema_pick?;
        let schema = document.block_editor_dynamic()?;
        let click = self.camera.world_to_screen(at, rect);
        let reach = HANDLE / 2.0 + EXTRA_PX;
        schema
            .handles(item)
            .into_iter()
            .find(|(_, p)| (self.camera.world_to_screen(*p, rect) - click).length() <= reach)
            .map(|(handle, _)| (item, handle))
    }

    pub(super) fn paint_block_schema(&self, painter: &Painter, rect: Rect, document: &Document) {
        let Some(schema) = document.block_editor_dynamic() else {
            return;
        };
        let picked = |item| self.schema_pick == Some(item);
        let font = FontId::proportional(12.0);
        let to_screen = |p| self.camera.world_to_screen(p, rect);
        for action in &schema.actions {
            let on = picked(DynamicItem::Action(action.id));
            let colour = if on { PICKED } else { SCHEMA };
            let shape = action_shape(schema, action, &to_screen, rect);
            if let Some(frame) = shape.frame {
                let width = if on { 2.0_f32 } else { 1.0 };
                painter.rect_stroke(
                    frame,
                    0.0,
                    Stroke::new(width, colour.gamma_multiply(if on { 1.0 } else { 0.6 })),
                    StrokeKind::Middle,
                );
            }
            painter.text(
                shape.label.left_bottom(),
                Align2::LEFT_BOTTOM,
                &action.name,
                font.clone(),
                colour.gamma_multiply(if on { 1.0 } else { 0.8 }),
            );
        }
        if let Some(item) = self.schema_pick {
            // The picked item's handles: hollow squares to press and move.
            for (_, at) in schema.handles(item) {
                let square = Rect::from_center_size(to_screen(at), egui::vec2(HANDLE, HANDLE));
                painter.rect_filled(square, 0.0, Color32::BLACK.gamma_multiply(0.6));
                painter.rect_stroke(
                    square,
                    0.0,
                    Stroke::new(1.5_f32, PICKED),
                    StrokeKind::Middle,
                );
            }
        }
        for parameter in &schema.parameters {
            let on = picked(DynamicItem::Parameter(parameter.id));
            let colour = if on { PICKED } else { SCHEMA };
            let stroke = Stroke::new(if on { 2.5_f32 } else { 1.5 }, colour);
            let shape = parameter_shape(parameter, &to_screen);
            if let Some(at) = shape.point {
                painter.circle_stroke(at, TICK, stroke);
            }
            if let Some((centre, radius)) = shape.ring {
                painter.circle_stroke(
                    centre,
                    radius,
                    Stroke::new(1.0_f32, colour.gamma_multiply(0.6)),
                );
            }
            if let Some((a, b)) = shape.line {
                painter.line_segment([a, b], stroke);
                let along = (b - a).normalized();
                if along.is_finite() {
                    let across = egui::vec2(-along.y, along.x) * TICK;
                    for end in [a, b] {
                        painter.line_segment([end - across, end + across], stroke);
                    }
                }
            }
            // Where an insert's grip will be: the one end that works, not both.
            if let Some(square) = shape.grip {
                painter.rect_filled(square, 0.0, colour);
                painter.rect_stroke(
                    square,
                    0.0,
                    Stroke::new(1.0_f32, Color32::BLACK),
                    StrokeKind::Outside,
                );
            }
            painter.text(
                shape.label.center_bottom(),
                Align2::CENTER_BOTTOM,
                &parameter.name,
                font.clone(),
                colour,
            );
        }
    }
}

#[cfg(test)]
#[path = "dynamic_overlay_tests.rs"]
mod tests;
