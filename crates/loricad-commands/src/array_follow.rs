//! Keeping a path array on its path: when the path object is changed, the
//! array is laid out along it again, in the same undo step as the change.
//!
//! An array whose own objects changed too (it was moved with its path, or its
//! source was edited) is left to whoever changed them, which has carried its
//! record along: laying it out again would only give its objects new ids.

use loricad_core::array::MAX_ITEMS;
use loricad_core::array_layout::{layout, with_overrides};
use loricad_core::{ArrayRecord, ArrayShape, Attributes, Entity};

use crate::{Changes, SetArrays, Transaction};

/// The most objects an array may hold for this to lay it out again.
const MAX_COPIES: usize = 200_000;

/// Apply `then`, the edits that follow `done`, and add to them those that
/// keep path arrays on their paths.
pub(crate) fn follow_after(
    document: &mut loricad_core::Document,
    then: &mut Vec<Box<dyn crate::Action>>,
    done: &Changes,
) {
    for next in then.iter_mut() {
        next.apply(document);
    }
    let mut tx = Transaction::new(document);
    follow(&mut tx, done);
    then.extend(tx.into_done());
}

/// Lay out again the path arrays whose path `changes` changed.
pub(crate) fn follow(tx: &mut Transaction, changes: &Changes) {
    let stale: Vec<ArrayRecord> = tx
        .document()
        .arrays()
        .iter()
        .filter(|a| {
            let ArrayShape::Path { path, .. } = a.shape else {
                return false;
            };
            let own = |id| changes.changed.contains(id) || changes.removed.contains(id);
            changes.changed.contains(&path) && !(a.sources.iter().chain(&a.items)).any(own)
        })
        .cloned()
        .collect();
    for record in stale {
        relay(tx, record);
    }
}

fn relay(tx: &mut Transaction, record: ArrayRecord) {
    let doc = tx.document();
    let (Some(anchor), Some(curve)) = (doc.array_anchor(&record), doc.array_curve(&record)) else {
        return;
    };
    let Some(items) = layout(&record.shape, anchor, Some(&curve)) else {
        return;
    };
    let sources: Vec<(Entity, Attributes)> = record
        .sources
        .iter()
        .filter_map(|id| doc.object(*id))
        .map(|o| (o.entity.clone(), o.attrs.clone()))
        .collect();
    if sources.len() != record.sources.len() || items.len() > MAX_ITEMS {
        return;
    }
    let items = with_overrides(items, &record.overrides);
    let live = (1..items.len()).filter(|i| items[*i].is_some());
    let data = record.data_sources(live);
    let items: Vec<_> = items.into_iter().flatten().collect();
    let copies: Vec<(Entity, Attributes)> = items
        .iter()
        .skip(1)
        .flat_map(|item| {
            let item = *item;
            sources
                .iter()
                .map(move |(e, attrs)| (item.apply(e), attrs.clone()))
        })
        .collect();
    if copies.len() > MAX_COPIES {
        return;
    }
    tx.remove(record.items.clone());
    let before = tx.document().objects().len();
    tx.add_copies_of(data, record.sources.len(), copies);
    let made: Vec<_> = tx.document().objects()[before..]
        .iter()
        .map(|o| o.id)
        .collect();
    let mut records = tx.document().arrays().to_vec();
    if let Some(slot) = records.iter_mut().find(|r| r.id == record.id) {
        *slot = ArrayRecord {
            items: made,
            ..record
        };
    }
    tx.perform(SetArrays::new(records));
}
