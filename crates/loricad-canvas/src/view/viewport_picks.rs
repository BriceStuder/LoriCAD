//! The viewports picked on a layout's sheet, as objects are selected: a
//! click on a border adds one (Shift+click takes it out), a selection window
//! or crossing adds those it covers (`viewports_in`), Esc drops them. They
//! show a grip at each corner while no command runs; pressing one gives the
//! app a [`ViewportGrip`] to edit (see `viewport_edit.rs` in the app).

use egui::{Painter, Rect, Stroke, StrokeKind};
use loricad_core::{Document, Entity, Layout, LayoutId, Point, ViewportId};

use super::{CanvasStyle, Space, View};
use crate::select::{selected, Region};

/// A pressed corner grip of a picked viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewportGrip {
    pub layout: LayoutId,
    pub viewport: ViewportId,
    /// The corner, in the order of `Viewport::corners`.
    pub corner: usize,
}

/// The viewports of `layout` that `region` selects, judged like a
/// rectangle drawn round each window: inside a window, or touched by a
/// crossing or fence.
pub fn viewports_in(layout: &Layout, region: &Region) -> Vec<ViewportId> {
    layout
        .viewports
        .iter()
        .filter(|v| v.is_valid())
        .filter(|v| {
            let b = v.paper_bounds();
            let frame = Entity::Rectangle {
                min: b.min,
                max: b.max,
            };
            selected(&frame, region)
        })
        .map(|v| v.id)
        .collect()
}

impl View {
    /// The viewport VPSCALE, VPLOCK and MSPACE act on: the last one picked.
    pub fn selected_viewport(&self) -> Option<ViewportId> {
        self.selected_viewports.last().copied()
    }

    /// Every viewport picked on the sheet, in the order they were picked.
    pub fn selected_viewports(&self) -> &[ViewportId] {
        &self.selected_viewports
    }

    /// Add a viewport to those picked.
    pub fn pick_viewport(&mut self, id: ViewportId) {
        if !self.selected_viewports.contains(&id) {
            self.selected_viewports.push(id);
        }
    }

    /// Take a viewport out of those picked.
    pub fn unpick_viewport(&mut self, id: ViewportId) {
        self.selected_viewports.retain(|v| *v != id);
    }

    pub fn clear_selected_viewport(&mut self) {
        self.selected_viewports.clear();
    }

    /// Forget picked viewports that are gone (erased, or undone), and all
    /// of them away from a layout's sheet.
    pub fn keep_existing_viewports(&mut self, document: &Document) {
        let layout = match self.space {
            Space::Paper(l) => document.layout(l),
            _ => None,
        };
        match layout {
            Some(layout) => self
                .selected_viewports
                .retain(|v| layout.viewport(*v).is_some()),
            None => self.selected_viewports.clear(),
        }
    }

    /// The picked viewports with their corners on the sheet, where grips show.
    fn gripped_viewports<'a>(
        &'a self,
        document: &'a Document,
    ) -> impl Iterator<Item = (LayoutId, ViewportId, [Point; 4])> + 'a {
        let layout = match self.space {
            Space::Paper(l) => document.layout(l),
            _ => None,
        };
        layout.into_iter().flat_map(move |layout| {
            self.selected_viewports.iter().filter_map(move |id| {
                // A clipped viewport has no corner grips: its outline is its shape.
                let vp = layout
                    .viewport(*id)
                    .filter(|v| v.is_valid() && v.clip.is_none())?;
                Some((layout.id, vp.id, vp.corners()))
            })
        })
    }

    /// The corner grip of a picked viewport within `tolerance` of `at` on the
    /// sheet, the nearest if several are.
    pub(super) fn viewport_grip_at(
        &self,
        document: &Document,
        at: Point,
        tolerance: f64,
    ) -> Option<ViewportGrip> {
        let mut best: Option<(f64, ViewportGrip)> = None;
        for (layout, viewport, corners) in self.gripped_viewports(document) {
            for (corner, c) in corners.iter().enumerate() {
                let d = (c.x - at.x).hypot(c.y - at.y);
                if d <= tolerance && best.is_none_or(|(b, _)| d < b) {
                    let grip = ViewportGrip {
                        layout,
                        viewport,
                        corner,
                    };
                    best = Some((d, grip));
                }
            }
        }
        best.map(|(_, grip)| grip)
    }

    /// The corner grips of the picked viewports, the one under the pointer lit.
    pub(super) fn paint_viewport_grips(
        &self,
        painter: &Painter,
        rect: Rect,
        style: &CanvasStyle,
        document: &Document,
        hovered: Option<ViewportGrip>,
    ) {
        let half = self.sizes.grip as f32 / 2.0;
        for (layout, viewport, corners) in self.gripped_viewports(document) {
            for (corner, c) in corners.iter().enumerate() {
                let here = ViewportGrip {
                    layout,
                    viewport,
                    corner,
                };
                let fill = if hovered == Some(here) {
                    style.snap
                } else {
                    style.selected
                };
                let at = self.camera.world_to_screen(*c, rect);
                let square = Rect::from_center_size(at, egui::vec2(2.0 * half, 2.0 * half));
                painter.rect_filled(square, 0.0, fill);
                let edge = Stroke::new(1.0_f32, style.background);
                painter.rect_stroke(square, 0.0, edge, StrokeKind::Middle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{Viewport, ViewportId};

    fn sheet() -> Layout {
        let mut layout = Document::default().new_layout("Sheet", 297.0, 210.0);
        layout.viewports = vec![
            Viewport::framing(ViewportId(1), Point::new(50.0, 50.0), 40.0, 20.0, None),
            Viewport::framing(ViewportId(2), Point::new(150.0, 50.0), 40.0, 20.0, None),
        ];
        layout
    }

    #[test]
    fn a_window_takes_the_viewports_inside_and_a_crossing_those_it_touches() {
        let layout = sheet();
        // Round the first viewport, crossing into the second.
        let corners = Region::rect_corners(Point::new(0.0, 0.0), Point::new(140.0, 100.0));
        let window = Region::Window(corners.clone());
        assert_eq!(viewports_in(&layout, &window), [ViewportId(1)]);
        let crossing = Region::Crossing(corners);
        assert_eq!(
            viewports_in(&layout, &crossing),
            [ViewportId(1), ViewportId(2)]
        );
        // Inside the second, touching no border.
        let inner = Region::rect_corners(Point::new(145.0, 45.0), Point::new(155.0, 55.0));
        assert!(viewports_in(&layout, &Region::Crossing(inner)).is_empty());
    }
}
