//! The selection on the GPU (step 6 of "Plan: GPU drawing"). Each place in
//! the drawing order has a bit, set while its object is selected, in a small
//! texture the shaders read (`marks` in `lines.wgsl`): a selected object's
//! segments are drawn again over everything as a glow and a brighter line,
//! and its text in the selection's colour, so selecting even the whole of a
//! large drawing only writes the bits again. A text's frame and a solid
//! hatch's outline are in the scene, drawn only in the highlight, and the
//! wide parts of a polyline and a text's underline take the selection's
//! colour. What the GPU paints live (a pattern hatch, a dimension, the
//! rest) is listed and highlighted live, as before.

use std::collections::BTreeSet;
use std::ops::Range;

use loricad_core::EntityId;

/// Texels to a row of the texture (`MARK_WIDTH` in `lines.wgsl`), each of 32
/// places in the drawing order: a row is 4 KB, which a texture's rows are
/// written in steps of.
pub const MARK_WIDTH: u32 = 1024;

/// Places in the drawing order to a row.
const PER_ROW: u32 = MARK_WIDTH * 32;

/// The rows of a texture for `orders` places (at least one).
pub fn rows(orders: u32) -> u32 {
    orders.div_ceil(PER_ROW).max(1)
}

/// The places in the drawing order each object takes, for the objects the
/// GPU draws whole and can highlight, sorted by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Owners(Vec<(EntityId, Range<u32>)>);

impl Owners {
    pub fn push(&mut self, id: EntityId, places: Range<u32>) {
        self.0.push((id, places));
    }

    /// Sorted, ready to be looked up.
    pub fn sorted(mut self) -> Self {
        self.0.sort_by_key(|(id, _)| *id);
        self
    }

    /// The places of `id`, if the GPU highlights it.
    pub fn of(&self, id: EntityId) -> Option<Range<u32>> {
        let at = self.0.binary_search_by_key(&id, |(id, _)| *id).ok()?;
        self.0.get(at).map(|(_, places)| places.clone())
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// The selection's bits, as the texture of `rows` rows holds them.
#[derive(Debug, Default, PartialEq)]
pub struct Marks {
    pub bits: Vec<u32>,
    /// Whether any bit is set (the highlight is drawn).
    pub any: bool,
    /// The selected objects the GPU does not highlight, painted live.
    pub live: BTreeSet<EntityId>,
}

/// The bits of `selection` for a scene whose objects take `owners`' places.
pub fn marks(owners: &Owners, selection: &BTreeSet<EntityId>, rows: u32) -> Marks {
    let mut bits = vec![0u32; (rows * MARK_WIDTH) as usize];
    let mut any = false;
    let mut live = BTreeSet::new();
    for id in selection {
        let Some(places) = owners.of(*id) else {
            live.insert(*id);
            continue;
        };
        for place in places {
            if let Some(word) = bits.get_mut((place / 32) as usize) {
                *word |= 1 << (place % 32);
                any = true;
            }
        }
    }
    Marks { bits, any, live }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_marks_its_places_and_one_not_owned_is_live() {
        let mut owners = Owners::default();
        owners.push(EntityId(9), 40..43);
        owners.push(EntityId(2), 0..1);
        let owners = owners.sorted();
        assert_eq!(owners.of(EntityId(9)), Some(40..43));
        assert_eq!(owners.of(EntityId(5)), None);
        let selection = BTreeSet::from([EntityId(9), EntityId(5)]);
        let m = marks(&owners, &selection, rows(100));
        assert_eq!(m.bits.len(), MARK_WIDTH as usize);
        assert_eq!(m.bits[0], 0);
        assert_eq!(m.bits[1], 0b111 << 8);
        assert!(m.any);
        assert_eq!(m.live, BTreeSet::from([EntityId(5)]));
    }

    #[test]
    fn the_scene_owns_what_the_gpu_draws_whole() {
        use crate::gpu::scene;
        use loricad_core::hatch::HatchPolyline;
        use loricad_core::hatch::{HatchBoundary, HatchFill, HatchLoop, HatchLoopFlags};
        use loricad_core::{Document, Entity, HatchEntity, MText, Point, TextStyleId};
        let p = Point::new;
        let square = HatchLoop {
            flags: HatchLoopFlags::default(),
            boundary: HatchBoundary::Polyline(HatchPolyline {
                vertices: vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0)],
                bulges: Vec::new(),
                closed: true,
            }),
            sources: Vec::new(),
        };
        let mut doc = Document::default();
        let line = doc.add(Entity::Line {
            start: p(0.0, 0.0),
            end: p(5.0, 0.0),
        });
        let words = MText::new(p(0.0, 2.0), 1.0, "A", TextStyleId::STANDARD);
        let text = doc.add(Entity::MText(Box::new(words)));
        let hatch = HatchEntity::new(vec![square], HatchFill::Solid);
        let filled = doc.add(Entity::Hatch(Box::new(hatch)));
        let dot = doc.add(Entity::Point { at: p(3.0, 3.0) });
        let scene = scene::build(&doc, &[]);
        assert_eq!(scene.owners.of(line).map(|r| r.len()), Some(1));
        assert_eq!(scene.owners.of(text).map(|r| r.len()), Some(1));
        assert_eq!(scene.owners.of(filled).map(|r| r.len()), Some(1));
        assert_eq!(scene.owners.of(dot), None, "what is painted live");
    }

    #[test]
    fn rows_hold_every_place() {
        assert_eq!(rows(0), 1);
        assert_eq!(rows(PER_ROW), 1);
        assert_eq!(rows(PER_ROW + 1), 2);
        let none = marks(&Owners::default(), &BTreeSet::new(), 1);
        assert!(!none.any);
    }
}
