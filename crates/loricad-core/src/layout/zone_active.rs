//! The scale zone the user made the active one: where zones overlap, it sizes
//! the annotations instead of the smallest. It is known by its viewports, so
//! it follows their view and scale, and there is none while they are all
//! erased or off.

use super::{ScaleZone, ViewportId};
use crate::Document;

impl Document {
    /// The active zone among `zones`, which are this drawing's
    /// (`scale_zones`). When viewports that shared the zone no longer show
    /// the same thing, it stays with the first of them that still has one.
    pub fn active_zone<'a>(&self, zones: &'a [ScaleZone]) -> Option<&'a ScaleZone> {
        self.active_zone
            .iter()
            .find_map(|id| zones.iter().find(|z| z.viewports.contains(id)))
    }

    /// The viewports the active zone was chosen by, whether or not they still
    /// have a zone.
    pub fn active_zone_viewports(&self) -> &[ViewportId] {
        &self.active_zone
    }

    /// Make the zone of these viewports the active one, or none with no
    /// viewport. Not an edit: neither undone nor saved.
    pub fn set_active_zone(&mut self, viewports: Vec<ViewportId>) {
        self.active_zone = viewports;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entity, LayoutId, Point, Viewport};

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn window(at: Point, size: f64, scale: f64) -> Viewport {
        let mut vp = Viewport::framing(p(150.0, 100.0), size, size, None);
        vp.view_center = at;
        vp.scale = scale;
        vp
    }

    /// A plan at 1:100 (20000 wide) with a detail at 1:20 (1000 wide) in its
    /// middle, the sizing on: the sheet, the plan's viewport, the detail's.
    fn drawing() -> (Document, LayoutId, ViewportId, ViewportId) {
        let mut doc = Document::default();
        let (sheet, first) = doc.add_new_layout("Plan", 420.0, 297.0);
        doc.remove(first);
        doc.set_zone_sizing(Some(true));
        let plan = doc.push_viewport(sheet, window(p(0.0, 0.0), 200.0, 0.01));
        let detail = doc.push_viewport(sheet, window(p(0.0, 0.0), 50.0, 0.05));
        (doc, sheet, plan, detail)
    }

    fn unit_at(doc: &Document, at: Point) -> Option<f64> {
        doc.annotation_zone(at).map(|z| z.paper_unit)
    }

    fn change(doc: &mut Document, id: ViewportId, change: impl FnOnce(&mut Viewport)) {
        let mut vp = doc.viewport(id).unwrap().clone();
        change(&mut vp);
        doc.replace(id, Entity::Viewport(Box::new(vp)));
    }

    #[test]
    fn the_active_zone_wins_over_a_smaller_one_and_only_inside_it() {
        let (mut doc, _, plan, detail) = drawing();
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(20.0));
        doc.set_active_zone(vec![plan]);
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(100.0));
        doc.set_active_zone(vec![detail]);
        assert_eq!(unit_at(&doc, p(5000.0, 0.0)), Some(100.0), "outside it");
        assert_eq!(unit_at(&doc, p(50_000.0, 0.0)), None, "outside them all");
        doc.set_active_zone(vec![plan]);
        doc.set_active_zone(Vec::new());
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(20.0));
    }

    #[test]
    fn a_viewport_worked_through_and_the_sizing_turned_off_come_first() {
        let (mut doc, sheet, plan, detail) = drawing();
        doc.set_active_zone(vec![plan]);
        doc.set_active_viewport(Some((sheet, detail)));
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(20.0));
        doc.set_active_viewport(None);
        doc.set_zone_sizing(Some(false));
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), None);
    }

    #[test]
    fn it_follows_its_viewport_and_goes_with_it() {
        let (mut doc, _, plan, _) = drawing();
        doc.set_active_zone(vec![plan]);
        change(&mut doc, plan, |vp| vp.scale = 0.005);
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(200.0));
        change(&mut doc, plan, |vp| vp.on = false);
        assert_eq!(doc.active_zone(&doc.scale_zones()), None);
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(20.0));
        change(&mut doc, plan, |vp| vp.on = true);
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(200.0), "on again");
        doc.remove(plan);
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(20.0));
    }

    #[test]
    fn a_shared_zone_stays_active_while_one_of_its_viewports_shows_it() {
        let (mut doc, sheet, plan, _) = drawing();
        let twin = doc.push_viewport(sheet, window(p(0.0, 0.0), 200.0, 0.01));
        let shared = doc.scale_zones()[0].viewports.clone();
        assert_eq!(shared, [plan, twin]);
        doc.set_active_zone(shared);
        change(&mut doc, twin, |vp| vp.scale = 0.005);
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(100.0), "the first's");
        doc.remove(plan);
        assert_eq!(unit_at(&doc, p(0.0, 0.0)), Some(200.0), "the one left");
    }
}
