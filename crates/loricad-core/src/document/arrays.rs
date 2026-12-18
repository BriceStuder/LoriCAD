//! The associative arrays of the drawing (see [`crate::array_record`]).

use std::collections::{BTreeSet, HashSet};

use super::Document;
use crate::array::Path;
use crate::{ArrayRecord, ArrayShape, Bounds, EntityId, Point};

impl Document {
    /// Every array record, in the order they were made.
    pub fn arrays(&self) -> &[ArrayRecord] {
        &self.arrays
    }

    /// The array a source or an item belongs to.
    pub fn array_holding(&self, id: EntityId) -> Option<&ArrayRecord> {
        self.arrays.iter().find(|a| a.holds(id))
    }

    /// `ids` with every object of the arrays they belong to: an array is
    /// picked as one object. Objects that are gone are left out of what is
    /// added, and an array with an object that cannot be selected is not
    /// added at all.
    pub fn expand_array_selection(&self, ids: Vec<EntityId>) -> Vec<EntityId> {
        if self.arrays.is_empty() || ids.is_empty() {
            return ids;
        }
        // Looked up by hash: an array can have thousands of objects, and
        // so can a selection.
        let mut seen: HashSet<EntityId> = ids.iter().copied().collect();
        let picked = seen.clone();
        let mut all = ids;
        for record in &self.arrays {
            let members = || record.sources.iter().chain(&record.items);
            if !members().any(|id| picked.contains(id)) {
                continue;
            }
            // An array with an object that cannot be picked (on a locked
            // layer, say) is not picked as one: that would leave it partly
            // picked and erased.
            let pickable =
                |o: &crate::Object| o.layout == self.active_layout() && self.is_selectable(o);
            if !members().filter_map(|id| self.object(*id)).all(pickable) {
                continue;
            }
            for id in members() {
                if self.object(*id).is_some() && seen.insert(*id) {
                    all.push(*id);
                }
            }
        }
        all
    }

    /// The array that `selection` is, whole: every object of one array that
    /// is still there, and nothing else. An array so selected shows the
    /// grips of the array, not those of its objects.
    pub fn selected_array(&self, selection: &BTreeSet<EntityId>) -> Option<&ArrayRecord> {
        let first = selection.iter().next()?;
        let record = self.array_holding(*first)?;
        let live = |id: &&EntityId| self.object(**id).is_some();
        let members = record.sources.iter().chain(&record.items).filter(live);
        let mut count = 0;
        for id in members {
            if !selection.contains(id) {
                return None;
            }
            count += 1;
        }
        (count == selection.len()).then_some(record)
    }

    /// The point `record` is arrayed from: the one it keeps, or the middle of
    /// its sources. `None` when no source is left to have a middle.
    pub fn array_anchor(&self, record: &ArrayRecord) -> Option<Point> {
        if let Some(base) = record.base {
            return Some(base);
        }
        let bounds = (record.sources.iter())
            .filter_map(|id| self.object(*id))
            .map(|o| o.bounds())
            .filter(Bounds::is_finite)
            .reduce(Bounds::union)?;
        Some(Point::new(
            (bounds.min.x + bounds.max.x) / 2.0,
            (bounds.min.y + bounds.max.y) / 2.0,
        ))
    }

    /// The curve a path array follows, run the way the array runs. `None` for
    /// another kind of array, or when the curve is gone or is no path.
    pub fn array_curve(&self, record: &ArrayRecord) -> Option<Path> {
        let ArrayShape::Path { path, reversed, .. } = record.shape else {
            return None;
        };
        let found = Path::of(self.get(path)?)?;
        Some(if reversed { found.reversed() } else { found })
    }

    /// Take `erased` objects out of the records: an array left with no source
    /// is dropped. The old records, for an undo, when anything changed.
    pub fn prune_arrays(&mut self, erased: &[EntityId]) -> Option<Vec<ArrayRecord>> {
        let gone: HashSet<EntityId> = erased.iter().copied().collect();
        let touched =
            |a: &ArrayRecord| a.sources.iter().chain(&a.items).any(|id| gone.contains(id));
        if !self.arrays.iter().any(touched) {
            return None;
        }
        let kept = self
            .arrays
            .iter()
            .filter_map(|a| {
                let a = if touched(a) {
                    a.without(&gone)
                } else {
                    a.clone()
                };
                (!a.sources.is_empty()).then_some(a)
            })
            .collect();
        Some(self.set_arrays(kept))
    }

    /// An id for a new array record: higher than every one there.
    pub fn next_array_id(&self) -> u64 {
        self.arrays.iter().map(|a| a.id).max().map_or(1, |m| m + 1)
    }

    /// Replace the records, returning the old ones. For the undoable action
    /// and for loading a file.
    pub fn set_arrays(&mut self, arrays: Vec<ArrayRecord>) -> Vec<ArrayRecord> {
        std::mem::replace(&mut self.arrays, arrays)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArrayShape, Point};

    fn record(id: u64, sources: &[u64], items: &[u64]) -> ArrayRecord {
        ArrayRecord {
            id,
            sources: sources.iter().map(|i| EntityId(*i)).collect(),
            items: items.iter().map(|i| EntityId(*i)).collect(),
            shape: ArrayShape::polar(Point::new(0.0, 0.0), 3, 1.0, true),
            base: None,
            overrides: Vec::new(),
        }
    }

    #[test]
    fn picking_one_object_of_an_array_picks_them_all_and_erasing_them_drops_the_record() {
        use crate::{Attributes, Entity, LayerId, Object};
        let mut doc = Document::default();
        for i in 1..=5 {
            doc.push(Object::new(
                EntityId(i),
                Entity::Point {
                    at: Point::new(i as f64, 0.0),
                },
                Attributes::on_layer(LayerId::DEFAULT),
                None,
            ));
        }
        doc.set_arrays(vec![record(1, &[1], &[2, 3])]);
        let picked = doc.expand_array_selection(vec![EntityId(3), EntityId(5)]);
        let mut sorted = picked.clone();
        sorted.sort();
        assert_eq!(sorted, [1, 2, 3, 5].map(EntityId), "5 is not in the array");
        assert_eq!(doc.expand_array_selection(vec![EntityId(5)]), [EntityId(5)]);
        // One item erased: the record stays without it. All of it: it goes.
        let old = doc.prune_arrays(&[EntityId(2)]).unwrap();
        assert_eq!(old[0].items.len(), 2);
        assert_eq!(doc.arrays()[0].items, [EntityId(3)]);
        assert_eq!(doc.arrays()[0].overrides.len(), 1);
        assert!(doc.prune_arrays(&[EntityId(5)]).is_none());
        doc.prune_arrays(&[EntityId(1), EntityId(3)]).unwrap();
        assert!(doc.arrays().is_empty());
    }

    #[test]
    fn an_array_with_an_object_on_a_locked_layer_is_not_picked_as_one() {
        use crate::{Attributes, Entity, Layer, Object};
        let mut doc = Document::default();
        let walls = doc.allocate_layer_id();
        doc.push_layer(Layer::new(walls, "Walls"));
        for i in 1..=3 {
            // The third is on Walls.
            let layer = if i == 3 {
                walls
            } else {
                crate::LayerId::DEFAULT
            };
            let at = Point::new(i as f64, 0.0);
            let object = Object::new(
                EntityId(i),
                Entity::Point { at },
                Attributes::on_layer(layer),
                None,
            );
            doc.push(object);
        }
        doc.set_arrays(vec![record(1, &[1], &[2, 3])]);
        let all = doc.expand_array_selection(vec![EntityId(1)]);
        assert_eq!(all.len(), 3);
        let mut layer = doc.layer(walls).cloned().unwrap();
        layer.locked = true;
        doc.replace_layer(layer);
        // Locked: a pick stays what it was, rather than part of the array.
        let one = doc.expand_array_selection(vec![EntityId(1)]);
        assert_eq!(one, [EntityId(1)]);
    }

    #[test]
    fn a_source_or_an_item_finds_its_array_and_ids_climb() {
        let mut doc = Document::default();
        assert_eq!(doc.next_array_id(), 1);
        doc.set_arrays(vec![record(1, &[1], &[2, 3]), record(4, &[10], &[11])]);
        assert_eq!(doc.array_holding(EntityId(3)).map(|a| a.id), Some(1));
        assert_eq!(doc.array_holding(EntityId(10)).map(|a| a.id), Some(4));
        assert!(doc.array_holding(EntityId(99)).is_none());
        assert_eq!(doc.next_array_id(), 5);
        let old = doc.set_arrays(Vec::new());
        assert_eq!(old.len(), 2);
        assert!(doc.arrays().is_empty());
    }
}
