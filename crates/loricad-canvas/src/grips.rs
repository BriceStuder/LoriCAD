//! Finding the grip under a point, among the selected objects.

use std::collections::BTreeSet;

use loricad_core::array_grip::{self, ArrayGrip};
use loricad_core::{Document, EntityId, GripKind, Point};

/// A grip of a selected object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GripHit {
    pub id: EntityId,
    /// The grip's index in `Entity::grips`, or for a grip of an array,
    /// a high offset (`ARRAY_GRIPS`) and the index among the array's grips.
    pub index: usize,
}

/// Where the indexes of an array's grips start: no object has so many.
const ARRAY_GRIPS: usize = 1 << 40;

impl GripHit {
    /// Grip `n` of the array that `id` belongs to.
    pub fn array(id: EntityId, n: usize) -> GripHit {
        GripHit {
            id,
            index: ARRAY_GRIPS + n,
        }
    }

    /// The index among an array's grips, when this is one of them.
    pub fn array_grip(&self) -> Option<usize> {
        self.index.checked_sub(ARRAY_GRIPS)
    }
}

/// The grips of the array that `selection` is, whole, and the object whose
/// grips they are named after (any of its objects: the first selected).
pub fn array_grips(
    document: &Document,
    selection: &BTreeSet<EntityId>,
) -> Option<(EntityId, Vec<ArrayGrip>)> {
    let record = document.selected_array(selection)?;
    let anchor = document.array_anchor(record)?;
    let grips = array_grip::grips(&record.shape, anchor, document.array_curve(record).as_ref());
    let id = *selection.iter().next()?;
    (!grips.is_empty()).then_some((id, grips))
}

/// The selected objects that show grips: not those of an array selected
/// whole, which shows the grips of the array instead ([`array_grips`]).
pub fn gripped<'a>(
    document: &'a Document,
    selection: &'a BTreeSet<EntityId>,
) -> impl Iterator<Item = &'a loricad_core::Object> {
    let whole = array_grips(document, selection).is_some();
    selection
        .iter()
        .filter(move |_| !whole)
        .filter_map(|id| document.object(*id))
        .filter(|o| document.is_selectable(o))
}

/// The grip nearest `at` within `tolerance` drawing units, in a view where a
/// screen pixel is `units_per_pixel` drawing units. Where grips coincide (two
/// objects sharing an end) the later object's wins.
pub fn grip_at(
    document: &Document,
    selection: &BTreeSet<EntityId>,
    at: Point,
    tolerance: f64,
    units_per_pixel: f64,
) -> Option<GripHit> {
    let mut best: Option<(f64, GripHit)> = None;
    if let Some((id, grips)) = array_grips(document, selection) {
        for (n, grip) in grips.iter().enumerate() {
            let d = (grip.at.x - at.x).hypot(grip.at.y - at.y);
            if d <= tolerance && best.is_none_or(|(b, _)| d <= b) {
                best = Some((d, GripHit::array(id, n)));
            }
        }
    }
    for object in gripped(document, selection) {
        for (index, grip) in object.entity.grips_at(units_per_pixel).iter().enumerate() {
            let d = (grip.at.x - at.x).hypot(grip.at.y - at.y);
            if d <= tolerance && best.is_none_or(|(b, _)| d <= b) {
                best = Some((
                    d,
                    GripHit {
                        id: object.id,
                        index,
                    },
                ));
            }
        }
    }
    best.map(|(_, hit)| hit)
}

/// Two stretch grips this close are the same point.
const SHARED: f64 = 1e-9;

/// `hot` plus the stretch grips of the other selected objects that sit on the
/// same points, so a corner two lines share moves as one.
pub fn with_shared(
    document: &Document,
    selection: &BTreeSet<EntityId>,
    hot: Vec<GripHit>,
    units_per_pixel: f64,
) -> Vec<GripHit> {
    let stretch_at = |hit: &GripHit| {
        let grip = document
            .object(hit.id)?
            .entity
            .grips_at(units_per_pixel)
            .get(hit.index)
            .copied()?;
        (grip.kind == GripKind::Stretch).then_some(grip.at)
    };
    let mut all = hot.clone();
    for at in hot.iter().filter_map(stretch_at) {
        for object in gripped(document, selection) {
            for (index, grip) in object.entity.grips_at(units_per_pixel).iter().enumerate() {
                let hit = GripHit {
                    id: object.id,
                    index,
                };
                let near = (grip.at.x - at.x).hypot(grip.at.y - at.y) <= SHARED;
                if near && grip.kind == GripKind::Stretch && !all.contains(&hit) {
                    all.push(hit);
                }
            }
        }
    }
    all
}

/// What pressing a grip does when some grips are already picked ("warm").
///
/// Shift toggles the grip in or out of the warm set and starts nothing.
/// Without Shift, pressing a warm grip makes every warm grip hot, the pressed
/// one first (it is the base point); pressing any other grip makes that one
/// alone hot and forgets the rest. Returns the hot grips, if any.
pub fn press_grip(warm: &mut Vec<GripHit>, pick: GripHit, shift: bool) -> Option<Vec<GripHit>> {
    if shift {
        match warm.iter().position(|w| *w == pick) {
            Some(at) => {
                warm.remove(at);
            }
            None => warm.push(pick),
        }
        return None;
    }
    let hot = if warm.contains(&pick) {
        let mut hot = vec![pick];
        hot.extend(warm.iter().copied().filter(|w| *w != pick));
        hot
    } else {
        vec![pick]
    };
    warm.clear();
    Some(hot)
}

/// Forget warm grips whose object is no longer selected.
pub fn keep_selected(warm: &mut Vec<GripHit>, selection: &BTreeSet<EntityId>) {
    warm.retain(|w| selection.contains(&w.id));
}

#[cfg(test)]
mod tests {
    use loricad_core::Entity;

    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn drawing() -> (Document, EntityId, EntityId) {
        let mut doc = Document::default();
        let a = doc.add(Entity::Line {
            start: p(0.0, 0.0),
            end: p(10.0, 0.0),
        });
        let b = doc.add(Entity::Line {
            start: p(10.0, 0.0),
            end: p(10.0, 10.0),
        });
        (doc, a, b)
    }

    #[test]
    fn a_table_offers_its_corner_column_and_row_grips() {
        let mut doc = Document::default();
        let table = loricad_core::Table::new(
            p(0.0, 0.0),
            2,
            3,
            8.0,
            30.0,
            2.5,
            loricad_core::TextStyleId::STANDARD,
        );
        let id = doc.add(Entity::Table(Box::new(table)));
        let selected: BTreeSet<_> = [id].into();
        // The far corner, the first column's right edge, the first row's bottom.
        for (at, index) in [(p(90.0, -16.0), 1), (p(30.0, 0.0), 2), (p(0.0, -8.0), 5)] {
            assert_eq!(
                grip_at(&doc, &selected, at, 1.0, 1.0),
                Some(GripHit { id, index })
            );
        }
    }

    /// A square arrayed 3 across, 5 apart: the source, then two items.
    fn arrayed() -> (Document, Vec<EntityId>) {
        let mut doc = Document::default();
        let square = |x: f64| Entity::Rectangle {
            min: p(x, 0.0),
            max: p(x + 2.0, 2.0),
        };
        let ids: Vec<EntityId> = [0.0, 5.0, 10.0].map(|x| doc.add(square(x))).to_vec();
        doc.set_arrays(vec![loricad_core::ArrayRecord {
            id: 1,
            sources: vec![ids[0]],
            items: ids[1..].to_vec(),
            shape: loricad_core::ArrayShape::Rectangular {
                columns: 3,
                rows: 1,
                column_spacing: 5.0,
                row_spacing: 5.0,
                ccs: loricad_core::Ccs::default(),
            },
            base: None,
            overrides: Vec::new(),
        }]);
        (doc, ids)
    }

    #[test]
    fn an_array_selected_whole_shows_its_own_grips_and_not_its_objects() {
        let (doc, ids) = arrayed();
        let whole: BTreeSet<_> = ids.iter().copied().collect();
        assert_eq!(gripped(&doc, &whole).count(), 0);
        // The base grip is at the middle of the source; the last column's
        // grip is two spacings along.
        let base = grip_at(&doc, &whole, p(1.0, 1.0), 0.5, 1.0).unwrap();
        assert_eq!(base.array_grip(), Some(0));
        let columns = grip_at(&doc, &whole, p(11.0, 1.0), 0.5, 1.0).unwrap();
        assert_eq!(columns.array_grip(), Some(1));
        assert!(whole.contains(&columns.id));
        // The corner of an object is no grip now.
        assert_eq!(grip_at(&doc, &whole, p(0.0, 0.0), 0.5, 1.0), None);
    }

    #[test]
    fn part_of_an_array_shows_the_grips_of_its_objects() {
        let (doc, ids) = arrayed();
        let part: BTreeSet<_> = ids[..2].iter().copied().collect();
        assert_eq!(gripped(&doc, &part).count(), 2);
        let hit = grip_at(&doc, &part, p(0.0, 0.0), 0.5, 1.0).unwrap();
        assert_eq!(hit.array_grip(), None);
    }

    #[test]
    fn only_selected_objects_offer_grips() {
        let (doc, a, _) = drawing();
        let none = BTreeSet::new();
        assert_eq!(grip_at(&doc, &none, p(0.0, 0.0), 1.0, 1.0), None);
        let selected: BTreeSet<_> = [a].into();
        assert_eq!(
            grip_at(&doc, &selected, p(0.2, 0.1), 1.0, 1.0),
            Some(GripHit { id: a, index: 0 })
        );
        assert_eq!(
            grip_at(&doc, &selected, p(5.0, 0.3), 1.0, 1.0),
            Some(GripHit { id: a, index: 2 }),
            "the middle"
        );
        assert_eq!(
            grip_at(&doc, &selected, p(5.0, 3.0), 1.0, 1.0),
            None,
            "too far"
        );
    }

    #[test]
    fn the_nearest_grip_wins_and_a_shared_end_goes_to_the_later_object() {
        let (doc, a, b) = drawing();
        let both: BTreeSet<_> = [a, b].into();
        // Nearer the first line's end than the second's other grips.
        assert_eq!(
            grip_at(&doc, &both, p(9.0, 0.0), 2.0, 1.0),
            Some(GripHit { id: b, index: 0 }),
            "(10, 0) is both objects' end; the later one wins"
        );
        assert_eq!(
            grip_at(&doc, &both, p(10.0, 9.5), 1.0, 1.0),
            Some(GripHit { id: b, index: 1 })
        );
    }

    #[test]
    fn a_shared_corner_brings_both_lines_ends_along() {
        let (doc, a, b) = drawing();
        let both: BTreeSet<_> = [a, b].into();
        let pressed = GripHit { id: b, index: 0 };
        assert_eq!(
            with_shared(&doc, &both, vec![pressed], 1.0),
            vec![pressed, GripHit { id: a, index: 1 }]
        );
        let only_b: BTreeSet<_> = [b].into();
        assert_eq!(
            with_shared(&doc, &only_b, vec![pressed], 1.0),
            vec![pressed]
        );
        let far = GripHit { id: b, index: 1 };
        assert_eq!(with_shared(&doc, &both, vec![far], 1.0), vec![far]);
    }

    #[test]
    fn shift_picks_grips_and_a_plain_press_on_one_makes_them_all_hot() {
        let hit = |n: u64, index| GripHit {
            id: EntityId(n),
            index,
        };
        let mut warm = Vec::new();
        assert_eq!(press_grip(&mut warm, hit(1, 0), true), None);
        assert_eq!(press_grip(&mut warm, hit(2, 1), true), None);
        assert_eq!(warm.len(), 2);
        // Shift again takes one back out.
        assert_eq!(press_grip(&mut warm, hit(1, 0), true), None);
        assert_eq!(warm, vec![hit(2, 1)]);
        assert_eq!(press_grip(&mut warm, hit(3, 2), true), None);
        // A plain press on a warm grip: all warm grips, the pressed one first.
        let hot = press_grip(&mut warm, hit(3, 2), false).unwrap();
        assert_eq!(hot, vec![hit(3, 2), hit(2, 1)]);
        assert!(warm.is_empty(), "they are hot now");
    }

    #[test]
    fn a_plain_press_on_a_cold_grip_makes_only_that_one_hot() {
        let hit = |n: u64, index| GripHit {
            id: EntityId(n),
            index,
        };
        let mut warm = vec![hit(1, 0), hit(2, 1)];
        assert_eq!(
            press_grip(&mut warm, hit(9, 0), false),
            Some(vec![hit(9, 0)])
        );
        assert!(warm.is_empty(), "the others are forgotten");
        let mut none = Vec::new();
        assert_eq!(
            press_grip(&mut none, hit(4, 3), false),
            Some(vec![hit(4, 3)])
        );
    }

    #[test]
    fn warm_grips_of_deselected_objects_are_dropped() {
        let hit = |n: u64| GripHit {
            id: EntityId(n),
            index: 0,
        };
        let mut warm = vec![hit(1), hit(2)];
        keep_selected(&mut warm, &[EntityId(2)].into());
        assert_eq!(warm, vec![hit(2)]);
    }

    #[test]
    fn a_locked_layer_shows_no_grips() {
        let mut doc = Document::default();
        let layer = doc.allocate_layer_id();
        doc.push_layer(loricad_core::Layer {
            locked: true,
            ..loricad_core::Layer::new(layer, "Locked")
        });
        let id = doc.add_with(
            Entity::Line {
                start: p(0.0, 0.0),
                end: p(10.0, 0.0),
            },
            loricad_core::Attributes::on_layer(layer),
        );
        let selected: BTreeSet<_> = [id].into();
        assert_eq!(grip_at(&doc, &selected, p(0.0, 0.0), 1.0, 1.0), None);
    }
}
