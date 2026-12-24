//! Scale zones: the part of model space each viewport shows, with the scale
//! it is shown at. A zone is worked out from its viewport whenever it is
//! wanted and never kept, so it always follows it.

use super::{same_scale, scale_label, LayoutId, Viewport, ViewportId};
use crate::{Document, Point};

/// How far the corners of two zones may lie apart, as a part of the zone's
/// size, for them to be the same one.
const SAME_CORNER: f64 = 1e-6;

/// A part of model space shown on paper at one scale.
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleZone {
    /// The layouts that show it, each named once.
    pub layouts: Vec<String>,
    /// The viewports that show it, in the order of the layouts.
    pub viewports: Vec<ViewportId>,
    /// The scale as it reads on the paper (0.02 for 1:50), whatever unit the
    /// drawing is in.
    pub scale: f64,
    /// How many drawing units make one unit of the paper (50 at 1:50 in a
    /// drawing in millimetres, 0.05 in metres): what a size on paper is
    /// multiplied by.
    pub paper_unit: f64,
    /// Its closed outline in model space: four corners, or the shape of a
    /// clipped viewport.
    pub outline: Vec<Point>,
}

impl ScaleZone {
    /// What the zone is called on screen: `Layout1, Layout2 - 1:50`.
    pub fn label(&self) -> String {
        format!("{} - {}", self.layouts.join(", "), scale_label(self.scale))
    }

    fn covers_the_same(&self, other: &ScaleZone) -> bool {
        let outline = &other.outline;
        let far = outline.first().map_or(0.0, |a| {
            outline
                .iter()
                .map(|b| (b.x - a.x).hypot(b.y - a.y))
                .fold(0.0, f64::max)
        });
        same_scale(self.scale, other.scale)
            && same_scale(self.paper_unit, other.paper_unit)
            && self.outline.len() == outline.len()
            && self
                .outline
                .iter()
                .zip(outline)
                .all(|(a, b)| (a.x - b.x).hypot(a.y - b.y) <= far * SAME_CORNER)
    }
}

impl Document {
    /// The zones of the viewports that are on, in the order of the layouts.
    /// Viewports that show the same thing at the same scale share one.
    pub fn scale_zones(&self) -> Vec<ScaleZone> {
        let place = |id: LayoutId| self.layouts().iter().position(|l| l.id == id);
        let mut viewports: Vec<_> = self
            .all_viewports()
            .filter(|(_, _, v)| v.on && v.is_valid())
            .filter_map(|(layout, id, v)| Some((place(layout)?, layout, id, v)))
            .collect();
        viewports.sort_by_key(|(place, ..)| *place);

        let mut zones: Vec<ScaleZone> = Vec::new();
        for (_, layout, id, viewport) in viewports {
            let next = self.zone_of(layout, id, viewport);
            match zones.iter_mut().find(|z| z.covers_the_same(&next)) {
                Some(zone) => {
                    let new = next.layouts.into_iter();
                    let new: Vec<_> = new.filter(|name| !zone.layouts.contains(name)).collect();
                    zone.layouts.extend(new);
                    zone.viewports.push(id);
                }
                None => zones.push(next),
            }
        }
        zones
    }

    /// The zone of one viewport of `layout`.
    pub(super) fn zone_of(
        &self,
        layout: LayoutId,
        id: ViewportId,
        viewport: &Viewport,
    ) -> ScaleZone {
        let shape = self.viewport_outline(layout, viewport).unwrap_or_else(|| {
            let b = viewport.paper_bounds();
            vec![
                b.min,
                Point::new(b.max.x, b.min.y),
                b.max,
                Point::new(b.min.x, b.max.y),
            ]
        });
        let sheet = self.layout(layout);
        // A sheet drawn to be plotted at another scale than 1:1.
        let plotted = sheet.and_then(|l| l.plot.scale.ratio()).unwrap_or(1.0);
        ScaleZone {
            layouts: sheet.map(|l| l.name.clone()).into_iter().collect(),
            viewports: vec![id],
            scale: viewport.scale / self.viewport_real_size(layout),
            paper_unit: 1.0 / (viewport.scale * plotted),
            outline: shape.iter().map(|p| viewport.paper_to_model(*p)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Attributes, Entity, InsertUnits, LayerId, Layout, Object, PlotSettings, Viewport};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn sheets(names: &[&str]) -> (Document, Vec<LayoutId>) {
        let mut doc = Document::default();
        let layouts: Vec<Layout> = names
            .iter()
            .map(|name| Layout {
                id: doc.allocate_layout_id(),
                name: (*name).to_owned(),
                width: 297.0,
                height: 210.0,
                plot: PlotSettings::for_layout(297.0, 210.0),
                paper_frozen: Vec::new(),
            })
            .collect();
        let ids = layouts.iter().map(|l| l.id).collect();
        doc.set_layouts(layouts);
        (doc, ids)
    }

    /// A 200 x 100 window showing the model round (1000, 500) at 1:50.
    fn window() -> Viewport {
        let mut vp = Viewport::framing(p(150.0, 100.0), 200.0, 100.0, None);
        vp.view_center = p(1000.0, 500.0);
        vp.scale = 0.02;
        vp
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).hypot(a.y - b.y) < 1e-6
    }

    #[test]
    fn a_zone_is_what_the_viewport_shows_and_follows_it() {
        let (mut doc, ids) = sheets(&["Plan"]);
        doc.push_viewport(ids[0], window());
        let zones = doc.scale_zones();
        assert_eq!(zones.len(), 1);
        assert_eq!(zones[0].label(), "Plan - 1:50");
        // 200 x 100 on paper is 10000 x 5000 at 1:50.
        assert!(close(zones[0].outline[0], p(-4000.0, -2000.0)));
        assert!(close(zones[0].outline[2], p(6000.0, 3000.0)));

        let (mut doc, ids) = sheets(&["Plan"]);
        let mut wider = window();
        wider.scale = 0.01;
        doc.push_viewport(ids[0], wider);
        let zone = &doc.scale_zones()[0];
        assert_eq!(zone.label(), "Plan - 1:100");
        assert!(close(zone.outline[2], p(11000.0, 5500.0)));
    }

    #[test]
    fn the_scale_is_the_one_on_paper_in_a_drawing_in_metres() {
        let (mut doc, ids) = sheets(&["Plan"]);
        let mut units = *doc.units();
        units.insert = InsertUnits::from_code(6).unwrap();
        doc.set_units(units);
        let mut vp = window();
        vp.scale = 20.0;
        doc.push_viewport(ids[0], vp);
        assert_eq!(doc.scale_zones()[0].label(), "Plan - 1:50");
    }

    #[test]
    fn a_turned_view_gives_a_turned_zone() {
        let (mut doc, ids) = sheets(&["Plan"]);
        let mut vp = window();
        vp.twist = std::f64::consts::FRAC_PI_2;
        doc.push_viewport(ids[0], vp.clone());
        let outline = &doc.scale_zones()[0].outline;
        assert!(close(outline[0], vp.paper_to_model(p(50.0, 50.0))));
        let side = (outline[1].x - outline[0].x, outline[1].y - outline[0].y);
        assert!(side.0.abs() < 1e-6 && (side.1.abs() - 10000.0).abs() < 1e-6);
    }

    #[test]
    fn viewports_showing_the_same_share_a_zone_and_others_do_not() {
        let (mut doc, ids) = sheets(&["A", "B"]);
        doc.push_viewport(ids[1], window());
        doc.push_viewport(ids[0], window());
        doc.push_viewport(ids[0], window());
        let mut detail = window();
        detail.scale = 0.05;
        doc.push_viewport(ids[1], detail);
        let labels: Vec<_> = doc.scale_zones().iter().map(ScaleZone::label).collect();
        assert_eq!(labels, ["A, B - 1:50", "B - 1:20"]);
    }

    #[test]
    fn a_viewport_that_is_off_has_no_zone() {
        let (mut doc, ids) = sheets(&["Plan"]);
        let mut vp = window();
        vp.on = false;
        doc.push_viewport(ids[0], vp);
        assert!(doc.scale_zones().is_empty());
    }

    #[test]
    fn a_clipped_viewport_gives_a_zone_of_its_shape() {
        let (mut doc, ids) = sheets(&["Plan"]);
        let border = doc.allocate_id();
        doc.push(Object::new(
            border,
            Entity::Polyline {
                points: vec![p(50.0, 50.0), p(250.0, 50.0), p(50.0, 150.0)],
                bulges: Vec::new(),
                widths: Vec::new(),
                closed: true,
            },
            Attributes::on_layer(LayerId(0)),
            Some(ids[0]),
        ));
        let mut vp = window();
        vp.clip = Some(border);
        doc.push_viewport(ids[0], vp);
        let outline = &doc.scale_zones()[0].outline;
        assert_eq!(outline.len(), 3);
        assert!(close(outline[1], p(6000.0, -2000.0)));
    }
}
