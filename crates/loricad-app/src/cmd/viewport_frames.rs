//! A clipped viewport and its outline are one window to the user: the
//! outline is what is picked (the viewport itself cannot be), and MOVE,
//! COPY, ROTATE, SCALE, STRETCH and the grips take the viewport along, view and
//! all. An unclipped viewport is an object like any other and needs nothing
//! here until it is turned to a slant: a viewport's own frame is always
//! level, so it is then given an outline (`record_turn`).
//! Reshaping or erasing the outline is `loricad_commands`'
//! `viewport_outlines`.

use loricad_commands::{AddCopies, Cancelled, Editor, Transaction, Wording};
use loricad_core::document::viewports::relinked_outlines;
use loricad_core::layout::clip::level_rectangle;
use loricad_core::{same_scale, Document, Entity, EntityId, Object, Point, Viewport};

use crate::zone_follow;

/// The viewports clipped by an outline among `ids`.
pub(crate) fn clipped_by(doc: &Document, ids: &[EntityId]) -> Vec<EntityId> {
    doc.all_viewports()
        .filter(|(_, _, v)| v.clip.is_some_and(|c| ids.contains(&c)))
        .map(|(_, id, _)| id)
        .collect()
}

/// What the property panels show and edit for the objects `ids`: a
/// clipped viewport's outline stands for its viewport.
pub(crate) fn as_shown(doc: &Document, ids: impl Iterator<Item = EntityId>) -> Vec<EntityId> {
    let clips: Vec<(EntityId, EntityId)> = (doc.all_viewports())
        .filter_map(|(_, id, v)| Some((v.clip?, id)))
        .collect();
    if clips.is_empty() {
        return ids.collect();
    }
    let mut seen = std::collections::HashSet::new();
    (ids.map(|id| clips.iter().find(|(c, _)| *c == id).map_or(id, |(_, v)| *v)))
        .filter(|id| seen.insert(*id))
        .collect()
}

/// `ids` with the viewports their outlines clip, which go along.
pub(crate) fn with_clipped(doc: &Document, mut ids: Vec<EntityId>) -> Vec<EntityId> {
    for id in clipped_by(doc, &ids) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// The objects picked before the command, or else those the user selects,
/// with the viewports clipped by outlines among them; and how many the user
/// picked (a clipped viewport counting as one with its outline).
pub(crate) fn pick_or_select(
    ed: &mut Editor,
    message: &str,
) -> Result<(Vec<EntityId>, usize), Cancelled> {
    let ids = ed.pickset_or_select(message)?;
    let count = ids.len();
    let ids = ed.read(move |doc| with_clipped(doc, ids))?;
    Ok((ids, count))
}

/// Record copies of `objects` moved by (`dx`, `dy`); a copied viewport is
/// clipped by the copy of its outline.
pub(crate) fn record_copy(
    tx: &mut Transaction<'_>,
    name: &str,
    objects: &[Object],
    dx: f64,
    dy: f64,
) {
    if objects.is_empty() {
        return;
    }
    let copies = (objects.iter())
        .map(|o| (o.entity.translated(dx, dy), o.attrs.clone()))
        .collect();
    let sources: Vec<EntityId> = objects.iter().map(|o| o.id).collect();
    let before = tx.document().objects().len();
    tx.perform(AddCopies::new(name, copies).with_sources(sources.clone()));
    let added: Vec<EntityId> = (tx.document().objects().iter().skip(before))
        .map(|o| o.id)
        .collect();
    relink(tx, &sources, &added);
}

/// Point the viewports among `copies` (made in order from `sources`) at
/// the copies of their outlines.
pub(crate) fn relink(tx: &mut Transaction<'_>, sources: &[EntityId], copies: &[EntityId]) {
    let pairs: Vec<_> = sources
        .iter()
        .copied()
        .zip(copies.iter().copied())
        .collect();
    for (id, entity) in relinked_outlines(tx.document(), copies, &pairs) {
        tx.modify(id, move |_| entity);
    }
}

/// What `entity` looks like turned, to show while the angle is asked: a
/// viewport is its border, at a slant.
pub(crate) fn as_turned(entity: &Entity, about: Point, angle: f64) -> Entity {
    let border = match entity {
        Entity::Viewport(v) => v.border(),
        _ => None,
    };
    border.as_ref().unwrap_or(entity).rotated(about, angle)
}

/// Record the objects `ids`, or copies of them, each made over by `change`,
/// clipped viewports going with their outlines. Returns the objects as they
/// were and, in the same order, the ids of those changed or added.
fn record_change(
    tx: &mut Transaction<'_>,
    ids: &[EntityId],
    copy: bool,
    change: impl Fn(&Entity) -> Entity,
) -> (Vec<Object>, Vec<EntityId>) {
    let mut seen = std::collections::HashSet::new();
    let objects: Vec<Object> = (with_clipped(tx.document(), ids.to_vec()).into_iter())
        .filter(|id| seen.insert(*id))
        .filter_map(|id| tx.document().object(id).cloned())
        .collect();
    let sources: Vec<EntityId> = objects.iter().map(|o| o.id).collect();
    if !copy {
        for o in &objects {
            tx.modify(o.id, |_| change(&o.entity));
        }
        return (objects, sources);
    }
    let copies = (objects.iter())
        .map(|o| (change(&o.entity), o.attrs.clone()))
        .collect();
    let before = tx.document().objects().len();
    tx.add_copies_of(sources.clone(), sources.len(), copies);
    let added: Vec<EntityId> = (tx.document().objects().iter().skip(before))
        .map(|o| o.id)
        .collect();
    relink(tx, &sources, &added);
    (objects, added)
}

/// Record the objects `ids`, or copies of them, scaled by `factor` about
/// `base`: a viewport's view with its window, clipped or not. The annotations
/// of the viewports follow their new scale; returns what to say of those. A
/// copy is a new viewport and gives no other a scale, so nothing follows it.
pub(crate) fn record_scale(
    tx: &mut Transaction<'_>,
    ids: &[EntityId],
    (base, factor): (Point, f64),
    copy: bool,
    zones_shown: bool,
) -> Vec<Wording> {
    if copy {
        record_change(tx, ids, copy, |e| e.scaled(base, factor));
        return Vec::new();
    }
    let doc = tx.document();
    let mut seen = std::collections::HashSet::new();
    let mut ids = with_clipped(doc, ids.to_vec());
    ids.retain(|id| seen.insert(*id));
    let viewports: Vec<(EntityId, Entity)> = (ids.iter())
        .filter_map(|id| {
            let was = doc.viewport(*id)?;
            let mut now = was.scaled(base, factor);
            if !same_scale(was.scale, now.scale) {
                now.give_scale(now.scale);
            }
            Some((*id, Entity::Viewport(Box::new(now))))
        })
        .collect();
    ids.retain(|id| viewports.iter().all(|(v, _)| v != id));
    let said = if viewports.is_empty() {
        Vec::new()
    } else {
        zone_follow::modify(tx, "Scale", viewports, zones_shown)
    };
    // From what they are by now: an annotation among them may have followed.
    for id in ids {
        tx.modify(id, |e| e.scaled(base, factor));
    }
    said
}

/// Record the objects `ids`, or copies of them, turned by `angle` about
/// `about`, clipped viewports going with their outlines. A window turned to
/// a slant gets an outline, on its own layer; one whose outline is a level
/// rectangle again goes without. Returns the viewports that lost theirs,
/// which are then picked themselves.
pub(crate) fn record_turn(
    tx: &mut Transaction<'_>,
    name: &str,
    ids: &[EntityId],
    (about, angle): (Point, f64),
    copy: bool,
) -> Vec<EntityId> {
    let (objects, turned) = record_change(tx, ids, copy, |e| e.rotated(about, angle));
    let mut level = Vec::new();
    for (o, &id) in objects.iter().zip(&turned) {
        let Entity::Viewport(was) = &o.entity else {
            continue;
        };
        if let Some(border) = was.border() {
            // A quarter turn leaves the border a rectangle.
            let border = border.rotated(about, angle);
            if level_rectangle(&border).is_none() {
                give_outline(tx, name, id, border);
            }
        } else if drop_level_outline(tx, id, &turned) {
            level.push(id);
        }
    }
    level
}

/// Clip the viewport `id` by `border`, added to its sheet with its layer,
/// colour and linetype.
fn give_outline(tx: &mut Transaction<'_>, name: &str, id: EntityId, border: Entity) {
    let Some(viewport) = tx.document().object(id).cloned() else {
        return;
    };
    let add = AddCopies::new(name, vec![(border, viewport.attrs)]);
    tx.perform(add.in_layout(viewport.layout));
    let outline = tx.document().objects().last().map(|o| o.id);
    tx.modify(id, |e| with_clip(e, outline));
}

/// Make the viewport `id` a plain rectangle when its outline, one of the
/// objects just turned, is a level rectangle; whether it was.
fn drop_level_outline(tx: &mut Transaction<'_>, id: EntityId, turned: &[EntityId]) -> bool {
    let doc = tx.document();
    let found = (doc.viewport(id))
        .and_then(|v| v.clip.filter(|c| turned.contains(c)).map(|c| (v, c)))
        .and_then(|(v, c)| Some((v.framed_by(level_rectangle(doc.get(c)?)?)?, c)));
    let Some((framed, outline)) = found else {
        return false;
    };
    tx.modify(id, |_| with_clip(&Entity::Viewport(Box::new(framed)), None));
    tx.remove(vec![outline]);
    true
}

/// The viewport `entity` clipped by `clip`.
fn with_clip(entity: &Entity, clip: Option<EntityId>) -> Entity {
    match entity {
        Entity::Viewport(v) => Entity::Viewport(Box::new(Viewport {
            clip,
            ..(**v).clone()
        })),
        _ => entity.clone(),
    }
}

/// A grip edit that moves (`shift`) or copies objects: record the clipped
/// viewports whose outline is among `ids` moved or copied with it, and
/// return those outlines, which the grip edit then leaves alone.
pub(crate) fn record_shift(
    tx: &mut Transaction<'_>,
    name: &str,
    ids: &[EntityId],
    shift: Option<(f64, f64)>,
    copy: bool,
) -> Vec<EntityId> {
    let Some((dx, dy)) = shift else {
        return Vec::new();
    };
    let viewports = clipped_by(tx.document(), ids);
    if viewports.is_empty() {
        return Vec::new();
    }
    let doc = tx.document();
    let outlines: Vec<EntityId> = (viewports.iter())
        .filter_map(|v| doc.viewport(*v)?.clip)
        .collect();
    let both: Vec<Object> = (outlines.iter().chain(&viewports))
        .filter_map(|id| doc.object(*id).cloned())
        .collect();
    if copy {
        record_copy(tx, name, &both, dx, dy);
    } else {
        for o in both {
            tx.modify(o.id, move |e| e.translated(dx, dy));
        }
    }
    outlines
}
