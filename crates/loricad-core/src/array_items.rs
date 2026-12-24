//! Which item of an array an object is, and what erasing one does to the
//! record. `ArrayRecord::items` holds the copies of every item that is still
//! there, one run of `sources.len()` objects per item, so an item's place in
//! the layout (what an [`ItemOverride`] names) is found by skipping the
//! places that were erased.

use std::collections::HashSet;

use crate::array::Placement;
use crate::array_motion::Motion;
use crate::{ArrayRecord, EntityId, ItemChange, ItemOverride, Point};

/// `placed` (an item's placement) with `motion` made to the item as well: a
/// move or a rotation, which a placement can hold. `None` for a scale or a
/// mirror, which it cannot.
pub fn moved_placement(placed: Placement, motion: Motion) -> Option<Placement> {
    match motion {
        Motion::Move { dx, dy } => Some(Placement {
            offset: placed.offset.translated(dx, dy),
            ..placed
        }),
        Motion::Rotate { about, angle } => {
            // Turning the turned-and-moved item about `about` is turning it
            // about its own pivot by the sum, moved by the difference.
            let to = Point::new(
                placed.pivot.x + placed.offset.x,
                placed.pivot.y + placed.offset.y,
            )
            .rotated(about, angle);
            Some(Placement {
                offset: Point::new(to.x - placed.pivot.x, to.y - placed.pivot.y),
                pivot: placed.pivot,
                angle: placed.angle + angle,
            })
        }
        Motion::Scale { .. } | Motion::Mirror { .. } => None,
    }
}

impl ArrayRecord {
    /// The layout index of each item still there, in the order of `items`
    /// (item 0, the objects themselves, is not among them).
    pub fn live_indices(&self) -> Vec<usize> {
        let per = self.sources.len().max(1);
        let erased = |i: &usize| {
            self.overrides
                .iter()
                .any(|o| o.index == *i && o.change == ItemChange::Erased)
        };
        (1..)
            .filter(|i| !erased(i))
            .take(self.items.len().div_ceil(per))
            .collect()
    }

    /// Each item still there with the objects that are its copies.
    pub fn item_runs(&self) -> impl Iterator<Item = (usize, &[EntityId])> {
        let per = self.sources.len().max(1);
        self.live_indices().into_iter().zip(self.items.chunks(per))
    }

    /// The objects the copies of a new layout take their plugin data from, in
    /// the order they are laid out, for the items at `indices`: an item that
    /// was there keeps its own, a new one gets that of the sources.
    pub fn data_sources(&self, indices: impl Iterator<Item = usize>) -> Vec<EntityId> {
        let runs: std::collections::HashMap<usize, &[EntityId]> = self
            .item_runs()
            .filter(|(_, run)| run.len() == self.sources.len())
            .collect();
        indices
            .flat_map(|i| runs.get(&i).copied().unwrap_or(&self.sources))
            .copied()
            .collect()
    }

    /// The record with item `index` placed as `placement` says, in place of
    /// what it had.
    pub fn with_placed(&self, index: usize, placement: Placement) -> ArrayRecord {
        let mut record = self.clone();
        record.overrides.retain(|o| o.index != index);
        record.overrides.push(ItemOverride {
            index,
            change: ItemChange::Placed(placement),
        });
        record.overrides.sort_by_key(|o| o.index);
        record
    }

    /// The layout index of the item `id` is a copy in; `None` for a source
    /// or an object that is not of the array.
    pub fn item_index(&self, id: EntityId) -> Option<usize> {
        let at = self.items.iter().position(|i| *i == id)?;
        self.live_indices()
            .get(at / self.sources.len().max(1))
            .copied()
    }

    /// The record with `gone` out of it. When a source is among them only
    /// those objects leave; otherwise an item with an object gone is erased
    /// as a whole, and recorded as such so that laying the array out again
    /// does not bring it back.
    pub fn without(&self, gone: &HashSet<EntityId>) -> ArrayRecord {
        let mut record = self.clone();
        record.sources.retain(|id| !gone.contains(id));
        if record.sources.len() != self.sources.len() {
            record.items.retain(|id| !gone.contains(id));
            return record;
        }
        let per = self.sources.len().max(1);
        let live = self.live_indices();
        record.items.clear();
        for (k, run) in self.items.chunks(per).enumerate() {
            if run.iter().any(|id| gone.contains(id)) {
                record.overrides.push(ItemOverride {
                    index: live[k],
                    change: ItemChange::Erased,
                });
            } else {
                record.items.extend_from_slice(run);
            }
        }
        record.overrides.sort_by_key(|o| o.index);
        record
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArrayShape, Point};

    fn record(sources: &[u64], items: &[u64]) -> ArrayRecord {
        ArrayRecord {
            id: 1,
            sources: sources.iter().map(|i| EntityId(*i)).collect(),
            items: items.iter().map(|i| EntityId(*i)).collect(),
            shape: ArrayShape::polar(Point::new(0.0, 0.0), 4, 1.0, true),
            base: None,
            overrides: Vec::new(),
        }
    }

    fn close(a: Point, b: Point) -> bool {
        (a.x - b.x).hypot(a.y - b.y) < 1e-9
    }

    #[test]
    fn moving_and_turning_an_item_agree_with_doing_it_to_its_objects() {
        let placed = Placement {
            offset: Point::new(3.0, 1.0),
            pivot: Point::new(1.0, 1.0),
            angle: 0.5,
        };
        let at = Point::new(2.0, -1.0);
        let motions = [
            Motion::Move { dx: 4.0, dy: -2.0 },
            Motion::Rotate {
                about: Point::new(-3.0, 5.0),
                angle: 1.1,
            },
        ];
        for motion in motions {
            let by_hand = match motion {
                Motion::Move { dx, dy } => placed.apply_point(at).translated(dx, dy),
                Motion::Rotate { about, angle } => placed.apply_point(at).rotated(about, angle),
                _ => unreachable!(),
            };
            let new = moved_placement(placed, motion).unwrap();
            assert!(close(new.apply_point(at), by_hand), "{motion:?}");
        }
        let scale = Motion::Scale {
            about: Point::new(0.0, 0.0),
            factor: 2.0,
        };
        assert!(moved_placement(placed, scale).is_none());
    }

    #[test]
    fn placing_an_item_replaces_what_it_had_and_keeps_the_order() {
        let a = record(&[1], &[2, 3, 4]).without(&gone(&[2]));
        let b = a
            .with_placed(3, Placement::STAY)
            .with_placed(3, Placement::STAY);
        let places: Vec<_> = b.overrides.iter().map(|o| o.index).collect();
        assert_eq!(places, [1, 3]);
        let runs: Vec<_> = b.item_runs().map(|(i, r)| (i, r.len())).collect();
        assert_eq!(runs, [(2, 1), (3, 1)]);
    }

    fn gone(ids: &[u64]) -> HashSet<EntityId> {
        ids.iter().map(|i| EntityId(*i)).collect()
    }

    #[test]
    fn an_erased_item_is_remembered_by_its_place_in_the_layout() {
        let a = record(&[1], &[2, 3, 4]);
        assert_eq!(a.item_index(EntityId(3)), Some(2));
        assert_eq!(a.item_index(EntityId(1)), None);
        let b = a.without(&gone(&[3]));
        assert_eq!(b.items, [2, 4].map(EntityId));
        assert_eq!(b.overrides.len(), 1);
        assert_eq!(
            (b.overrides[0].index, b.overrides[0].change),
            (2, ItemChange::Erased)
        );
        // The item after it keeps its place in the layout.
        assert_eq!(b.item_index(EntityId(4)), Some(3));
        let c = b.without(&gone(&[2]));
        assert_eq!(c.items, [4].map(EntityId));
        let places: Vec<_> = c.overrides.iter().map(|o| o.index).collect();
        assert_eq!(places, [1, 2]);
        assert_eq!(c.item_index(EntityId(4)), Some(3));
    }

    #[test]
    fn an_item_of_several_objects_goes_whole_and_a_source_takes_its_copies() {
        let a = record(&[1, 2], &[3, 4, 5, 6]);
        let b = a.without(&gone(&[4]));
        assert_eq!(b.items, [5, 6].map(EntityId));
        assert_eq!(b.item_index(EntityId(6)), Some(2));
        let c = a.without(&gone(&[1]));
        assert_eq!(c.sources, [EntityId(2)]);
        assert!(c.overrides.is_empty());
        assert_eq!(c.items, [3, 4, 5, 6].map(EntityId));
    }
}
