//! What a hatch draws, kept between frames.
//!
//! Working out a hatch (its fill area and pattern strokes) is far more than
//! drawing it, so the result is kept per object and thrown away when the
//! hatch changes. The cache is checked by content, not only told: each entry
//! keeps the hatch it was made from and is reused only while the hatch is
//! equal to it, so an edit, an undo, or another drawing's object that happens
//! to share an id can never show a stale picture. [`HatchCache::invalidate`]
//! frees entries early (the app calls it for the ids of a `Changes`).
//!
//! Curves are followed to a tolerance in whole powers of two, so zooming
//! rebuilds a hatch only when it crosses one.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::hatch_shade::Shaded;
use loricad_core::hatch::{
    EvaluatedHatch, HatchEntity, HatchError, HatchFill, HatchGradient, HatchLimits,
};
use loricad_core::{EntityId, Point};
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers,
};

/// Most hatches kept. When it is full, the least recently used are let go
/// until a quarter of the room is free again, so the hatches in use stay.
const MAX_ENTRIES: usize = 512;
/// Most strokes kept over all entries, let go of the same way.
const MAX_KEPT_STROKES: usize = 2_000_000;

/// Triangles of a filled area, relative to `origin` so that single
/// precision is enough far from the drawing's origin.
pub struct SolidMesh {
    pub origin: Point,
    pub vertices: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// A hatch that was worked out.
pub struct Worked {
    pub evaluated: EvaluatedHatch,
    /// The smallest distance between pattern lines in drawing units, or
    /// `None` for a solid fill.
    pub spacing: Option<f64>,
    mesh: OnceCell<Option<SolidMesh>>,
    /// A gradient fill's gradient and its coloured triangles (boxed, as
    /// most hatches have none).
    gradient: Option<Box<(HatchGradient, OnceCell<Option<Shaded>>)>>,
}

impl Worked {
    /// The triangles of the filled area, made on first use.
    pub fn mesh(&self) -> Option<&SolidMesh> {
        self.mesh
            .get_or_init(|| tessellate(&self.evaluated))
            .as_ref()
    }

    /// A gradient fill's coloured triangles, made on first use.
    pub fn shaded(&self) -> Option<&Shaded> {
        let (gradient, shaded) = self.gradient.as_deref()?;
        shaded
            .get_or_init(|| {
                let triangles = crate::hatch_shade::triangles(self.mesh()?)?;
                crate::hatch_shade::shade(gradient, &self.evaluated.fill, triangles)
            })
            .as_ref()
    }
}

/// The outcome for one hatch.
pub enum Outcome {
    Worked(Worked),
    /// It could not be worked out (too dense, a broken boundary); what can
    /// still be shown is its boundary.
    Failed {
        error: HatchError,
        boundary: Vec<Vec<Point>>,
    },
}

struct Entry {
    hatch: HatchEntity,
    bucket: i32,
    outcome: Rc<Outcome>,
    /// When it was last asked for.
    used: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum HatchKey {
    Object(EntityId),
    BlockPiece(EntityId, usize),
}

impl HatchKey {
    fn owner(self) -> EntityId {
        match self {
            Self::Object(id) | Self::BlockPiece(id, _) => id,
        }
    }
}

/// Hatches worked out so far, by object or block instance and piece.
#[derive(Default)]
pub struct HatchCache {
    entries: HashMap<HatchKey, Entry>,
    /// The one hatch that is not in the drawing yet (a command's preview).
    preview: Option<Entry>,
    strokes: usize,
    clock: u64,
}

fn strokes_of(outcome: &Outcome) -> usize {
    match outcome {
        Outcome::Worked(w) => w.evaluated.strokes.len() + w.evaluated.dots.len(),
        Outcome::Failed { .. } => 0,
    }
}

/// The smallest gap between the lines of a pattern.
fn spacing_of(hatch: &HatchEntity) -> Option<f64> {
    let HatchFill::Pattern(p) = &hatch.fill else {
        return None;
    };
    p.lines
        .iter()
        .map(|l| {
            let (s, c) = l.angle.sin_cos();
            (l.offset[0] * -s + l.offset[1] * c).abs()
        })
        .reduce(f64::min)
}

fn work(hatch: &HatchEntity, tolerance: f64, limits: &HatchLimits) -> Outcome {
    match hatch.evaluate(tolerance, limits) {
        Ok(evaluated) => Outcome::Worked(Worked {
            evaluated,
            spacing: spacing_of(hatch),
            mesh: OnceCell::new(),
            gradient: match &hatch.fill {
                HatchFill::Gradient(g) => Some(Box::new((g.clone(), OnceCell::new()))),
                _ => None,
            },
        }),
        Err(error) => Outcome::Failed {
            error,
            boundary: hatch.contours(tolerance).unwrap_or_default(),
        },
    }
}

pub(crate) fn tessellate(done: &EvaluatedHatch) -> Option<SolidMesh> {
    let origin = Point::new(
        (done.bounds.min.x + done.bounds.max.x) / 2.0,
        (done.bounds.min.y + done.bounds.max.y) / 2.0,
    );
    let mut builder = Path::builder();
    for contour in &done.fill {
        let mut points = contour
            .iter()
            .map(|p| point((p.x - origin.x) as f32, (p.y - origin.y) as f32));
        let Some(first) = points.next() else {
            continue;
        };
        builder.begin(first);
        for p in points {
            builder.line_to(p);
        }
        builder.end(true);
    }
    let mut buffers: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    // The loops are oriented so that both rules agree.
    let options = FillOptions::default().with_fill_rule(FillRule::EvenOdd);
    FillTessellator::new()
        .tessellate_path(
            &builder.build(),
            &options,
            &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| v.position().to_array()),
        )
        .ok()?;
    Some(SolidMesh {
        origin,
        vertices: buffers.vertices,
        indices: buffers.indices,
    })
}

/// The tolerance bucket (a power of two) at or below `tolerance`.
fn bucket_of(tolerance: f64) -> i32 {
    tolerance.max(1e-12).log2().floor().clamp(-40.0, 40.0) as i32
}

impl HatchCache {
    /// What `hatch` draws for a model or layout object, or for a preview.
    pub fn get(
        &mut self,
        id: Option<EntityId>,
        hatch: &HatchEntity,
        tolerance: f64,
        limits: &HatchLimits,
    ) -> Rc<Outcome> {
        self.get_keyed(id.map(HatchKey::Object), hatch, tolerance, limits)
    }

    /// What `hatch` draws for an object, a block piece, or a preview.
    pub(crate) fn get_keyed(
        &mut self,
        id: Option<HatchKey>,
        hatch: &HatchEntity,
        tolerance: f64,
        limits: &HatchLimits,
    ) -> Rc<Outcome> {
        let bucket = bucket_of(tolerance);
        self.clock += 1;
        let found = match id {
            Some(id) => self.entries.get_mut(&id),
            None => self.preview.as_mut(),
        };
        if let Some(e) = found.filter(|e| e.bucket == bucket && e.hatch == *hatch) {
            e.used = self.clock;
            return Rc::clone(&e.outcome);
        }
        let outcome = Rc::new(work(hatch, f64::from(bucket).exp2(), limits));
        let entry = Entry {
            hatch: hatch.clone(),
            bucket,
            outcome: Rc::clone(&outcome),
            used: self.clock,
        };
        match id {
            Some(id) => {
                if let Some(old) = self.entries.remove(&id) {
                    self.strokes = self.strokes.saturating_sub(strokes_of(&old.outcome));
                }
                if self.entries.len() >= MAX_ENTRIES || self.strokes > MAX_KEPT_STROKES {
                    self.make_room();
                }
                self.entries.insert(id, entry);
                self.strokes += strokes_of(&outcome);
            }
            None => self.preview = Some(entry),
        }
        outcome
    }

    /// Forget the objects with these ids (a command changed them).
    pub fn invalidate(&mut self, ids: impl IntoIterator<Item = EntityId>) {
        let ids: HashSet<_> = ids.into_iter().collect();
        if ids.is_empty() {
            return;
        }
        self.entries.retain(|key, entry| {
            if ids.contains(&key.owner()) {
                self.strokes = self.strokes.saturating_sub(strokes_of(&entry.outcome));
                false
            } else {
                true
            }
        });
    }

    /// Let the least recently used hatches go until a quarter of each limit
    /// is free.
    fn make_room(&mut self) {
        let mut by_age: Vec<(u64, HatchKey)> =
            self.entries.iter().map(|(id, e)| (e.used, *id)).collect();
        by_age.sort_unstable();
        for (_, id) in by_age {
            if self.entries.len() <= MAX_ENTRIES * 3 / 4 && self.strokes <= MAX_KEPT_STROKES * 3 / 4
            {
                break;
            }
            if let Some(old) = self.entries.remove(&id) {
                self.strokes = self.strokes.saturating_sub(strokes_of(&old.outcome));
            }
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.preview = None;
        self.strokes = 0;
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::hatch::{
        HatchBoundary, HatchLoop, HatchLoopFlags, HatchPattern, HatchPolyline, PatternCatalog,
        PatternType,
    };

    use super::*;

    fn square(side: f64) -> HatchLoop {
        HatchLoop {
            flags: HatchLoopFlags::default(),
            boundary: HatchBoundary::Polyline(HatchPolyline {
                vertices: vec![
                    Point::new(0.0, 0.0),
                    Point::new(side, 0.0),
                    Point::new(side, side),
                    Point::new(0.0, side),
                ],
                bulges: Vec::new(),
                closed: true,
            }),
            sources: Vec::new(),
        }
    }

    fn striped(side: f64) -> HatchEntity {
        let def = PatternCatalog::parse("*L, l\n0, 0,0, 0,1\n");
        let p = HatchPattern::from_definition(
            def.find("L").unwrap(),
            PatternType::Custom,
            1.0,
            0.0,
            Point::default(),
        )
        .unwrap();
        HatchEntity::new(vec![square(side)], HatchFill::Pattern(p))
    }

    #[test]
    fn a_hatch_is_worked_out_once_and_again_only_when_it_changes() {
        let mut cache = HatchCache::default();
        let limits = HatchLimits::default();
        let id = EntityId(1);
        let h = striped(10.0);
        let a = cache.get(Some(id), &h, 0.01, &limits);
        let b = cache.get(Some(id), &h, 0.01, &limits);
        assert!(Rc::ptr_eq(&a, &b), "the same hatch is reused");
        // The same id with another hatch (an edit, or another drawing).
        let c = cache.get(Some(id), &striped(20.0), 0.01, &limits);
        assert!(!Rc::ptr_eq(&a, &c));
        let Outcome::Worked(w) = &*c else {
            panic!("worked out");
        };
        // Lines at y = 0 to 20, the two along the edges included.
        assert_eq!(w.evaluated.strokes.len(), 21);
        // A tolerance in the same power of two is the same entry; another is not.
        let d = cache.get(Some(id), &striped(20.0), 0.012, &limits);
        assert!(Rc::ptr_eq(&c, &d));
        let e = cache.get(Some(id), &striped(20.0), 0.002, &limits);
        assert!(!Rc::ptr_eq(&c, &e));
    }

    #[test]
    fn invalidate_frees_entries_and_the_count_of_strokes() {
        let mut cache = HatchCache::default();
        let limits = HatchLimits::default();
        cache.get(Some(EntityId(1)), &striped(10.0), 0.01, &limits);
        cache.get(Some(EntityId(2)), &striped(10.0), 0.01, &limits);
        let hatch = striped(10.0);
        let first = cache.get_keyed(
            Some(HatchKey::BlockPiece(EntityId(1), 0)),
            &hatch,
            0.01,
            &limits,
        );
        let second = cache.get_keyed(
            Some(HatchKey::BlockPiece(EntityId(1), 1)),
            &hatch,
            0.01,
            &limits,
        );
        assert!(!Rc::ptr_eq(&first, &second));
        assert_eq!(cache.len(), 4);
        cache.invalidate([EntityId(1)]);
        assert_eq!(cache.len(), 1);
        cache.invalidate([EntityId(2), EntityId(9)]);
        assert!(cache.is_empty());
        assert_eq!(cache.strokes, 0);
    }

    #[test]
    fn the_cache_stays_bounded() {
        let mut cache = HatchCache::default();
        let limits = HatchLimits::default();
        let h = striped(3.0);
        for i in 0..(MAX_ENTRIES as u64 * 2) {
            cache.get(Some(EntityId(i)), &h, 0.01, &limits);
        }
        assert!(cache.len() <= MAX_ENTRIES);
    }

    #[test]
    fn a_full_cache_lets_go_of_the_oldest_and_keeps_the_hatch_in_use() {
        let mut cache = HatchCache::default();
        let limits = HatchLimits::default();
        let h = striped(3.0);
        let in_use = cache.get(Some(EntityId(0)), &h, 0.01, &limits);
        for i in 1..(MAX_ENTRIES as u64 * 2) {
            cache.get(Some(EntityId(i)), &h, 0.01, &limits);
            // The hatch in use is drawn again on every repaint.
            let again = cache.get(Some(EntityId(0)), &h, 0.01, &limits);
            assert!(Rc::ptr_eq(&in_use, &again), "lost at {i}");
            assert!(cache.len() <= MAX_ENTRIES);
        }
        let counted: usize = cache.entries.values().map(|e| strokes_of(&e.outcome)).sum();
        assert_eq!(cache.strokes, counted);
    }

    #[test]
    fn a_hatch_that_cannot_be_worked_out_still_has_its_boundary() {
        let mut cache = HatchCache::default();
        let dense = {
            let def = PatternCatalog::parse("*L, l\n0, 0,0, 0,1e-7\n");
            let p = HatchPattern::from_definition(
                def.find("L").unwrap(),
                PatternType::Custom,
                1.0,
                0.0,
                Point::default(),
            )
            .unwrap();
            HatchEntity::new(vec![square(100.0)], HatchFill::Pattern(p))
        };
        let out = cache.get(Some(EntityId(1)), &dense, 0.01, &HatchLimits::default());
        let Outcome::Failed { error, boundary } = &*out else {
            panic!("too dense");
        };
        assert!(matches!(error, HatchError::TooDense { .. }));
        assert_eq!(boundary.len(), 1);
    }

    #[test]
    fn a_solid_square_is_two_triangles_around_its_own_middle() {
        let mut cache = HatchCache::default();
        let h = HatchEntity::new(vec![square(10.0)], HatchFill::Solid);
        let out = cache.get(None, &h, 0.01, &HatchLimits::default());
        let Outcome::Worked(w) = &*out else {
            panic!("worked out");
        };
        let mesh = w.mesh().unwrap();
        assert_eq!(mesh.origin, Point::new(5.0, 5.0));
        assert_eq!(mesh.indices.len(), 6);
        assert!(mesh
            .vertices
            .iter()
            .all(|v| v[0].abs() <= 5.0 && v[1].abs() <= 5.0));
    }
}
