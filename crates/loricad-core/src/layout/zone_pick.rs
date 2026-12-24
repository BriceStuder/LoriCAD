//! Which scale zone sizes an annotation, and the drawing's own switch for it.

use super::clip::signed_area;
use super::{same_scale, ScaleZone};
use crate::xref_clip::inside;
use crate::{Document, Entity, Point};

impl ScaleZone {
    /// Whether `p`, in model space, is within the zone's outline.
    pub fn contains(&self, p: Point) -> bool {
        self.outline.len() > 2 && inside(p, &self.outline)
    }

    fn area(&self) -> f64 {
        signed_area(&self.outline).abs()
    }
}

/// Whether a scale zone sizes objects of this kind.
pub fn is_annotation(entity: &Entity) -> bool {
    matches!(
        entity,
        Entity::Text(_)
            | Entity::MText(_)
            | Entity::Dimension(_)
            | Entity::Leader(_)
            | Entity::MLeader(_)
    )
}

impl Document {
    /// Whether annotations begun in a scale zone take their size from it;
    /// `None` when it was never chosen, which is off (a drawing from before
    /// there were zones, or from another program).
    pub fn zone_sizing(&self) -> Option<bool> {
        self.zone_sizing
    }

    /// Turn it on or off. Returns what it was.
    pub fn set_zone_sizing(&mut self, on: Option<bool>) -> Option<bool> {
        std::mem::replace(&mut self.zone_sizing, on)
    }

    /// The zone that sizes an annotation begun at `p` in the space being
    /// worked in: the viewport's own when working through one, else the active
    /// zone if it holds the point, else the smallest that does (the larger
    /// scale of two as large).
    /// None on a sheet, outside every zone, or with the sizing off.
    pub fn annotation_zone(&self, p: Point) -> Option<ScaleZone> {
        if self.zone_sizing != Some(true) {
            return None;
        }
        self.zone_at(&self.zones_here(), p).cloned()
    }

    /// The zones an annotation of the space being worked in can be in: that
    /// of the viewport worked through, or all of them; none on a sheet.
    pub(super) fn zones_here(&self) -> Vec<ScaleZone> {
        if self.active_layout().is_some() {
            return Vec::new();
        }
        let Some((layout, id)) = self.active_viewport() else {
            return self.scale_zones();
        };
        let viewport = self.viewport(id).filter(|v| v.is_valid());
        let own = viewport.map(|v| self.zone_of(layout, id, v));
        own.into_iter().collect()
    }

    /// The one of `zones` (`zones_here`) an annotation begun at `p` is in.
    pub(super) fn zone_at<'a>(&self, zones: &'a [ScaleZone], p: Point) -> Option<&'a ScaleZone> {
        if self.active_viewport().is_some() {
            return zones.first();
        }
        if let Some(active) = self.active_zone(zones).filter(|z| z.contains(p)) {
            return Some(active);
        }
        let holding = zones.iter().filter(|z| z.contains(p));
        holding.min_by(|a, b| {
            if same_scale(a.area(), b.area()) {
                b.scale.total_cmp(&a.scale)
            } else {
                a.area().total_cmp(&b.area())
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Attributes, InsertUnits, LayerId, LayoutId, Object, PaperUnits, PlotScale, Viewport,
    };

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// A drawing with the sizing on and one sheet with no viewport.
    fn drawing() -> (Document, LayoutId) {
        let mut doc = Document::default();
        let (sheet, viewport) = doc.add_new_layout("Plan", 420.0, 297.0);
        doc.remove(viewport);
        doc.set_zone_sizing(Some(true));
        (doc, sheet)
    }

    /// A window of `size` paper units at `scale` round the model's `at`.
    fn window(at: Point, size: f64, scale: f64) -> Viewport {
        let mut vp = Viewport::framing(p(150.0, 100.0), size, size, None);
        vp.view_center = at;
        vp.scale = scale;
        vp
    }

    fn unit_at(doc: &Document, at: Point) -> Option<f64> {
        doc.annotation_zone(at).map(|z| z.paper_unit)
    }

    #[test]
    fn a_size_on_paper_is_right_whatever_the_unit_and_the_sheet() {
        for (code, scale, unit) in [
            (4, 0.02, 50.0),
            (5, 0.2, 5.0),
            (6, 20.0, 0.05),
            (0, 0.02, 50.0),
        ] {
            let (mut doc, sheet) = drawing();
            let mut units = *doc.units();
            units.insert = InsertUnits::from_code(code).unwrap();
            doc.set_units(units);
            doc.push_viewport(sheet, window(p(0.0, 0.0), 100.0, scale));
            let zone = doc.annotation_zone(p(0.0, 0.0)).unwrap();
            assert!((zone.paper_unit - unit).abs() < 1e-9, "unit {code}");
            assert_eq!(zone.label(), "Plan - 1:50");
        }
        // A sheet in inches: a size is in inches too.
        let (mut doc, sheet) = drawing();
        let mut layouts = doc.layouts().to_vec();
        layouts[0].plot.paper_units = PaperUnits::Inches;
        doc.set_layouts(layouts);
        doc.push_viewport(sheet, window(p(0.0, 0.0), 10.0, 0.5));
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(2.0));
        // A sheet drawn in metres, plotted 1000 mm to a unit.
        let mut layouts = doc.layouts().to_vec();
        layouts[0].plot.paper_units = PaperUnits::Millimeters;
        layouts[0].plot.scale = PlotScale::Custom {
            paper_units: 1000.0,
            drawing_units: 1.0,
        };
        doc.set_layouts(layouts);
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(0.002));
    }

    #[test]
    fn the_smallest_zone_that_holds_the_point_wins() {
        let (mut doc, sheet) = drawing();
        doc.push_viewport(sheet, window(p(500.0, 0.0), 50.0, 0.05));
        doc.push_viewport(sheet, window(p(0.0, 0.0), 200.0, 0.01));
        assert_eq!(unit_at(&doc, p(500.0, 0.0)), Some(20.0));
        assert_eq!(unit_at(&doc, p(-500.0, 0.0)), Some(100.0));
        assert_eq!(unit_at(&doc, p(50_000.0, 0.0)), None);
        // The same area at two scales: the larger one.
        doc.push_viewport(sheet, window(p(500.0, 0.0), 100.0, 0.1));
        assert_eq!(unit_at(&doc, p(500.0, 0.0)), Some(10.0));
    }

    #[test]
    fn turned_and_clipped_zones_are_judged_by_their_outline() {
        let (mut doc, sheet) = drawing();
        let mut turned = window(p(0.0, 0.0), 100.0, 1.0);
        turned.twist = std::f64::consts::FRAC_PI_4;
        doc.push_viewport(sheet, turned);
        assert!(unit_at(&doc, p(65.0, 0.0)).is_some(), "a corner");
        assert!(unit_at(&doc, p(45.0, 45.0)).is_none(), "in its box only");

        let (mut doc, sheet) = drawing();
        let border = doc.allocate_id();
        doc.push(Object::new(
            border,
            Entity::Polyline {
                points: vec![p(100.0, 50.0), p(200.0, 50.0), p(100.0, 150.0)],
                bulges: Vec::new(),
                widths: Vec::new(),
                closed: true,
            },
            Attributes::on_layer(LayerId::DEFAULT),
            Some(sheet),
        ));
        let mut clipped = window(p(0.0, 0.0), 100.0, 1.0);
        clipped.clip = Some(border);
        doc.push_viewport(sheet, clipped);
        assert!(unit_at(&doc, p(-40.0, -40.0)).is_some());
        assert!(unit_at(&doc, p(40.0, 40.0)).is_none());
    }

    #[test]
    fn a_viewport_worked_through_gives_its_own_scale_and_a_sheet_none() {
        let (mut doc, sheet) = drawing();
        doc.push_viewport(sheet, window(p(0.0, 0.0), 50.0, 0.05));
        let plan = doc.push_viewport(sheet, window(p(0.0, 0.0), 200.0, 0.01));
        doc.set_active_viewport(Some((sheet, plan)));
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(100.0));
        doc.set_active_viewport(None);
        doc.set_active_layout(Some(sheet));
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), None);
    }

    #[test]
    fn nothing_is_sized_unless_the_drawing_says_so() {
        let (mut doc, sheet) = drawing();
        doc.push_viewport(sheet, window(p(0.0, 0.0), 50.0, 0.05));
        for off in [None, Some(false)] {
            doc.set_zone_sizing(off);
            assert_eq!(unit_at(&doc, p(0.0, 0.0)), None);
        }
        assert_eq!(Document::default().zone_sizing(), None);
    }
}
