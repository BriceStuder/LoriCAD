//! The image-definition table and the drawing's raster display settings.

use std::collections::HashMap;

use super::{after, Document};
use crate::{Entity, RasterImageDef, RasterImageDefId, RasterSettings};

impl Document {
    /// Image definitions in table order.
    pub fn raster_defs(&self) -> &[RasterImageDef] {
        &self.raster_defs
    }

    pub fn raster_def(&self, id: RasterImageDefId) -> Option<&RasterImageDef> {
        self.raster_defs.iter().find(|d| d.id == id)
    }

    /// The definition called `name`, ignoring ASCII case.
    pub fn raster_def_by_name(&self, name: &str) -> Option<&RasterImageDef> {
        self.raster_defs
            .iter()
            .find(|d| d.name.eq_ignore_ascii_case(name))
    }

    /// The definition whose saved path is `path`, exactly.
    pub fn raster_def_by_path(&self, path: &str) -> Option<&RasterImageDef> {
        self.raster_defs.iter().find(|d| d.path == path)
    }

    /// A definition name no other definition has (ignoring ASCII case),
    /// starting from `wanted`: control characters are dropped, an empty name
    /// is "image", a long one is cut, and a taken one gets " 1", " 2" and so on.
    pub fn unique_raster_name(&self, wanted: &str) -> String {
        let cleaned: String = wanted.chars().filter(|c| !c.is_control()).collect();
        let base: String = cleaned.trim().chars().take(240).collect();
        let base = if base.is_empty() {
            "image".to_owned()
        } else {
            base
        };
        let mut name = base.clone();
        let mut n = 0_u32;
        while self.raster_def_by_name(&name).is_some() {
            n += 1;
            name = format!("{base} {n}");
        }
        name
    }

    pub fn next_raster_def_id(&self) -> u64 {
        self.next_raster_def_id
    }

    /// Hand out a fresh definition id and advance the counter.
    pub fn allocate_raster_def_id(&mut self) -> RasterImageDefId {
        let id = RasterImageDefId(self.next_raster_def_id);
        self.next_raster_def_id = after(self.next_raster_def_id);
        id
    }

    /// Add a definition; the caller keeps ids unique and the counter ahead.
    pub fn push_raster_def(&mut self, def: RasterImageDef) {
        self.next_raster_def_id = self.next_raster_def_id.max(after(def.id.0));
        self.raster_defs.push(def);
    }

    /// Swap in the whole table and counter, returning what was there (what
    /// the undo action uses).
    pub fn replace_raster_defs(
        &mut self,
        defs: Vec<RasterImageDef>,
        next: u64,
    ) -> (Vec<RasterImageDef>, u64) {
        (
            std::mem::replace(&mut self.raster_defs, defs),
            std::mem::replace(&mut self.next_raster_def_id, next),
        )
    }

    /// Make sure a deleted definition's id is never reissued.
    pub fn reserve_raster_def_ids(&mut self, next: u64) {
        self.next_raster_def_id = self.next_raster_def_id.max(next);
    }

    pub fn raster_settings(&self) -> RasterSettings {
        self.raster_settings
    }

    /// Replace the raster display settings, returning the old ones.
    pub fn set_raster_settings(&mut self, settings: RasterSettings) -> RasterSettings {
        std::mem::replace(&mut self.raster_settings, settings)
    }

    /// The pictures' snap points, found in the background.
    pub fn raster_features(&self) -> &crate::RasterFeatures {
        &self.raster_features
    }

    /// How many image entities name this definition. It scans the objects; a
    /// manager listing many definitions should call [`Document::raster_use_counts`]
    /// once instead of this in a per-row loop.
    pub fn raster_uses(&self, id: RasterImageDefId) -> usize {
        self.objects()
            .iter()
            .filter(|o| matches!(&o.entity, Entity::Image(i) if i.def == id))
            .count()
    }

    /// One scan of the objects for every definition, for the Image Manager and
    /// `-IMAGE ?`.
    pub fn raster_use_counts(&self) -> HashMap<RasterImageDefId, usize> {
        let mut counts = HashMap::new();
        for object in self.objects() {
            if let Entity::Image(image) = &object.entity {
                *counts.entry(image.def).or_insert(0) += 1;
            }
        }
        counts
    }

    /// Whether any image entity names this definition.
    pub fn raster_in_use(&self, id: RasterImageDefId) -> bool {
        self.objects()
            .iter()
            .any(|o| matches!(&o.entity, Entity::Image(i) if i.def == id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, RasterResolutionUnits};

    fn def(id: u64, name: &str) -> RasterImageDef {
        RasterImageDef {
            id: RasterImageDefId(id),
            name: name.to_owned(),
            path: "scan.png".to_owned(),
            size_px: (10, 20),
            pixel_size: (1.0, 1.0),
            loaded: true,
            resolution_units: RasterResolutionUnits::None,
        }
    }

    fn picture() -> Entity {
        Entity::Image(Box::new(
            crate::ImageEntity::new(
                RasterImageDefId(1),
                Point::new(0.0, 0.0),
                Point::new(1.0, 0.0),
                Point::new(0.0, 1.0),
                (10, 20),
            )
            .unwrap(),
        ))
    }

    fn line() -> Entity {
        Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 1.0),
        }
    }

    #[test]
    fn a_picture_is_over_the_lines_only_after_the_last_object_that_is_not_a_picture() {
        let order = |entities: Vec<Entity>| {
            let doc = Document::from_entities(entities);
            let over = doc.pictures_over_lines(None);
            doc.objects()
                .iter()
                .map(|o| over.contains(&o.id))
                .collect::<Vec<_>>()
        };
        assert_eq!(order(vec![picture(), line()]), [false, false], "behind");
        assert_eq!(order(vec![line(), picture()]), [false, true], "over");
        assert_eq!(
            order(vec![picture(), line(), picture(), picture()]),
            [false, false, true, true],
            "every picture after the last line"
        );
        assert_eq!(
            order(vec![picture(), line(), picture(), line()]),
            [false; 4]
        );
        assert_eq!(
            order(vec![picture(), picture()]),
            [true, true],
            "no lines at all"
        );
        assert!(Document::default().pictures_over_lines(None).is_empty());
    }

    #[test]
    fn ids_are_handed_out_and_never_reused_after_reserve() {
        let mut doc = Document::default();
        assert_eq!(doc.next_raster_def_id(), 1);
        let a = doc.allocate_raster_def_id();
        let b = doc.allocate_raster_def_id();
        assert_eq!((a.0, b.0), (1, 2));
        doc.reserve_raster_def_ids(100);
        let c = doc.allocate_raster_def_id();
        assert_eq!(c.0, 100);
    }

    #[test]
    fn use_counts_find_each_reference() {
        let mut doc = Document::default();
        doc.push_raster_def(def(1, "scan"));
        let entity = crate::ImageEntity::new(
            RasterImageDefId(1),
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.0, 1.0),
            (10, 20),
        )
        .unwrap();
        doc.add(Entity::Image(Box::new(entity)));
        doc.add(Entity::Image(Box::new(
            crate::ImageEntity::new(
                RasterImageDefId(1),
                Point::new(5.0, 5.0),
                Point::new(1.0, 0.0),
                Point::new(0.0, 1.0),
                (10, 20),
            )
            .unwrap(),
        )));
        assert_eq!(doc.raster_uses(RasterImageDefId(1)), 2);
        assert_eq!(doc.raster_use_counts()[&RasterImageDefId(1)], 2);
        assert!(doc.raster_in_use(RasterImageDefId(1)));
    }

    fn placed(size: (u32, u32)) -> Entity {
        Entity::Image(Box::new(
            crate::ImageEntity::new(
                RasterImageDefId(1),
                Point::new(0.0, 0.0),
                Point::new(1.0, 0.0),
                Point::new(0.0, 1.0),
                size,
            )
            .unwrap(),
        ))
    }

    #[test]
    fn an_image_must_match_the_size_its_definition_knows() {
        let mut doc = Document::default();
        doc.push_raster_def(def(1, "scan"));
        doc.add(placed((10, 20)));
        assert_eq!(doc.validate(), Ok(()));
        doc.add(placed((11, 20)));
        assert!(matches!(
            doc.validate(),
            Err(crate::validate::DocumentError::BadRasterImage(..))
        ));
    }

    #[test]
    fn an_image_may_have_any_size_when_its_definition_has_none() {
        let mut doc = Document::default();
        let mut unsized_def = def(1, "scan");
        unsized_def.size_px = (0, 0);
        unsized_def.pixel_size = (0.0, 0.0);
        doc.push_raster_def(unsized_def);
        doc.add(placed((11, 20)));
        assert_eq!(doc.validate(), Ok(()));
    }

    #[test]
    fn a_wanted_name_is_made_unique_and_usable() {
        let mut doc = Document::default();
        assert_eq!(doc.unique_raster_name("scan"), "scan");
        assert_eq!(doc.unique_raster_name("  "), "image");
        assert_eq!(
            doc.unique_raster_name(
                "a
b"
            ),
            "ab"
        );
        assert_eq!(
            doc.unique_raster_name(&"x".repeat(400)).chars().count(),
            240
        );
        doc.push_raster_def(def(1, "scan"));
        assert_eq!(doc.unique_raster_name("SCAN"), "SCAN 1");
        doc.push_raster_def(def(2, "scan 1"));
        assert_eq!(doc.unique_raster_name("scan"), "scan 2");
    }

    #[test]
    fn a_definition_is_found_by_its_saved_path() {
        let mut doc = Document::default();
        doc.push_raster_def(def(1, "scan"));
        assert_eq!(doc.raster_def_by_path("scan.png").map(|d| d.id.0), Some(1));
        assert!(doc.raster_def_by_path("other.png").is_none());
    }

    #[test]
    fn the_settings_change_and_come_back() {
        let mut doc = Document::default();
        let old = doc.raster_settings();
        let mut changed = old;
        changed.frame = crate::ImageFrameMode::Hidden;
        doc.set_raster_settings(changed);
        assert_eq!(doc.raster_settings().frame, crate::ImageFrameMode::Hidden);
        doc.set_raster_settings(old);
        assert_eq!(doc.raster_settings(), old);
    }
}
