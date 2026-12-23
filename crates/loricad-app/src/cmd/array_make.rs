//! What the array commands share to make an array: the objects arrayed, the
//! preview of the copies, the check that an array is not too big, and adding
//! the copies (with the record that makes the array associative).

use std::sync::Arc;

use loricad_commands::{Cancelled, Editor, SetArrays};
use loricad_core::array::{Placement, MAX_ITEMS};
use loricad_core::array_layout::with_overrides;
use loricad_core::{ArrayRecord, ArrayShape, Attributes, Bounds, Entity, EntityId, Point};
use loricad_ui::key;

use crate::defaults::EditorDefaults;
use loricad_commands::Wording;

/// The most objects one array may add.
const MAX_COPIES: usize = 200_000;
/// The most objects the preview draws.
pub(crate) const PREVIEW_LIMIT: usize = 2_000;

/// Objects that take the place of an array's, once it is laid out again.
pub(crate) struct Replacement {
    /// The objects they replace, which are erased.
    pub old: Vec<EntityId>,
    /// How far they are moved to be lined up with the array.
    pub dx: f64,
    pub dy: f64,
}

/// The objects an array copies.
pub(crate) struct Source {
    /// The objects, which are still in the drawing.
    pub ids: Vec<EntityId>,
    pub objects: Vec<(Entity, Attributes)>,
    pub bounds: Bounds,
    /// Set when these objects replace those of the array being edited.
    pub replaces: Option<Replacement>,
}

impl Source {
    /// These objects moved as `by` says, to replace others.
    pub fn shifted(mut self, by: Replacement) -> Source {
        let (dx, dy) = (by.dx, by.dy);
        for (entity, _) in &mut self.objects {
            *entity = entity.translated(dx, dy);
        }
        self.bounds = Bounds {
            min: self.bounds.min.translated(dx, dy),
            max: self.bounds.max.translated(dx, dy),
        };
        self.replaces = Some(by);
        self
    }

    /// The width and height of the objects together, for default spacings:
    /// one and a half times each (a side with no size takes the other's).
    pub fn spacing(&self) -> (f64, f64) {
        let (w, h) = (
            self.bounds.max.x - self.bounds.min.x,
            self.bounds.max.y - self.bounds.min.y,
        );
        let side = |a: f64, b: f64| match (a > 1e-9, b > 1e-9) {
            (true, _) => a,
            (false, true) => b,
            _ => 1.0,
        };
        (1.5 * side(w, h), 1.5 * side(h, w))
    }

    pub fn center(&self) -> Point {
        Point::new(
            (self.bounds.min.x + self.bounds.max.x) / 2.0,
            (self.bounds.min.y + self.bounds.max.y) / 2.0,
        )
    }
}

/// The objects `ids` names, with their size together; `None` when none are
/// left.
pub(crate) fn read_source(ed: &Editor, ids: Vec<EntityId>) -> Result<Option<Source>, Cancelled> {
    ed.read(move |doc| {
        let found: Vec<_> = ids.iter().filter_map(|id| doc.object(*id)).collect();
        let bounds = (found.iter().map(|o| o.bounds()))
            .filter(Bounds::is_finite)
            .reduce(Bounds::union)?;
        let objects = found
            .iter()
            .map(|o| (o.entity.clone(), o.attrs.clone()))
            .collect();
        let ids = found.iter().map(|o| o.id).collect();
        Some(Source {
            ids,
            objects,
            bounds,
            replaces: None,
        })
    })
}

/// What the preview shows: the copies, up to [`PREVIEW_LIMIT`] objects.
pub(crate) fn ghost(source: &Source, items: &[Placement]) -> impl Fn(Point) -> Vec<Entity> {
    let shown: Vec<Entity> = items
        .iter()
        .skip(1)
        .flat_map(|item| source.objects.iter().map(|(e, _)| item.apply(e)))
        .take(PREVIEW_LIMIT)
        .collect();
    let shown = Arc::new(shown);
    move |_| shown.as_ref().clone()
}

/// Whether an array of `items` copies of the objects is small enough; says
/// why not.
pub(crate) fn fits(ed: &Editor, source: &Source, items: usize) -> bool {
    let copies = items.saturating_sub(1).saturating_mul(source.objects.len());
    if items > MAX_ITEMS || copies > MAX_COPIES {
        let said = Wording::new(
            key!("The array would have %{items}; the most is %{most}."),
            &[("most", &MAX_ITEMS.to_string())],
        );
        ed.say(said.part("items", crate::text::items(items)));
        return false;
    }
    true
}

/// Say what is being made, with whether it will be associative.
pub(crate) fn say_type(ed: &Editor, kind: &str) {
    let associative = !ed.defaults().array_plain.get();
    ed.say(match (kind, associative) {
        ("Rectangular", true) => key!("Type = Rectangular  Associative = Yes"),
        ("Rectangular", false) => key!("Type = Rectangular  Associative = No"),
        ("Polar", true) => key!("Type = Polar  Associative = Yes"),
        ("Polar", false) => key!("Type = Polar  Associative = No"),
        (_, true) => key!("Type = Path  Associative = Yes"),
        (_, false) => key!("Type = Path  Associative = No"),
    });
}

/// Add every item but the first (the objects themselves) as one undo step,
/// and, when the array is associative, record it. With `editing` the items of
/// that array are replaced instead, and its record updated.
pub(crate) fn make(
    ed: &Editor,
    source: Source,
    items: Vec<Placement>,
    shape: ArrayShape,
    editing: Option<ArrayRecord>,
) -> Result<(), Cancelled> {
    // What was done to single items by hand stays done.
    let overrides = editing.as_ref().map_or(&[][..], |old| &old.overrides);
    let items = with_overrides(items, overrides);
    let live = (1..items.len()).filter(|i| items[*i].is_some());
    // Replacement objects bring their own plugin data to every item.
    let data = match &editing {
        Some(old) if source.replaces.is_none() => old.data_sources(live),
        _ => live.flat_map(|_| source.ids.iter().copied()).collect(),
    };
    let items: Vec<Placement> = items.into_iter().flatten().collect();
    let count = items.len();
    let keep = editing.is_some() || !ed.defaults().array_plain.get();
    let copies: Vec<(Entity, Attributes)> = items
        .iter()
        .skip(1)
        .flat_map(|item| {
            source
                .objects
                .iter()
                .map(move |(e, attrs)| (item.apply(e), attrs.clone()))
        })
        .collect();
    if copies.is_empty() && editing.is_none() {
        return Ok(());
    }
    let sources = source.ids;
    let replaces = source.replaces;
    ed.transaction("Array", move |tx| {
        if let Some(old) = &editing {
            tx.remove(old.items.clone());
        }
        // Replacement objects are lined up where the old ones were.
        if let Some(r) = replaces.as_ref().filter(|r| r.dx != 0.0 || r.dy != 0.0) {
            for id in &sources {
                tx.modify(*id, |e| e.translated(r.dx, r.dy));
            }
        }
        let before = tx.document().objects().len();
        tx.add_copies_of(data, sources.len(), copies);
        let made: Vec<EntityId> = tx.document().objects()[before..]
            .iter()
            .map(|o| o.id)
            .collect();
        if keep {
            let mut records = tx.document().arrays().to_vec();
            match &editing {
                Some(old) => {
                    if let Some(slot) = records.iter_mut().find(|r| r.id == old.id) {
                        *slot = ArrayRecord {
                            items: made,
                            shape,
                            ..old.clone()
                        };
                    }
                }
                None => records.push(ArrayRecord {
                    id: tx.document().next_array_id(),
                    sources,
                    items: made,
                    shape,
                    base: None,
                    overrides: Vec::new(),
                }),
            }
            tx.perform(SetArrays::new(records));
        }
        // The record holds the new objects now, so these leave it.
        if let Some(r) = replaces {
            tx.remove(r.old);
        }
        Ok(())
    })?;
    ed.say(Wording::new(key!("Array of %{items}."), &[]).part("items", crate::text::items(count)));
    Ok(())
}
