//! Which annotations follow a viewport given another scale. An annotation
//! keeps the scale it was made at, not the viewport: it follows when it is at
//! the scale the viewport had, lies in what the viewport shows, and no other
//! viewport still shows it at that scale. So a sheet never changes because of
//! another, and the annotations of a plan shown on two sheets follow once
//! both have changed.

use std::collections::HashMap;

use super::{same_scale, LayoutId, ScaleZone, Viewport, ViewportId};
use crate::{Attributes, DimKind, Document, Entity, EntityId, LayerId, Object, Point};

/// What a change of scale does to the annotations made at the old one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZoneFollowing {
    /// Those that follow, at their new size and scale.
    pub resized: Vec<(EntityId, Entity, Attributes)>,
    /// How many of them take each new scale, as it reads on the paper.
    pub scales: Vec<(f64, usize)>,
    /// Those another viewport still shows at their scale, sheet by sheet.
    pub held: Vec<Held>,
    /// How many are on a locked layer.
    pub locked: usize,
    /// How many cannot be made at another size.
    pub fixed: usize,
}

/// Annotations left as they are for the sheet that still shows them so.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    /// The layout's name.
    pub layout: String,
    /// Their scale, as it reads on the paper.
    pub scale: f64,
    pub count: usize,
}

impl ZoneFollowing {
    pub fn is_empty(&self) -> bool {
        self.resized.is_empty() && self.held.is_empty() && self.locked + self.fixed == 0
    }
}

/// Looser than `same_scale`: a scale read from a file another program wrote
/// is still the same one.
pub(super) fn same_unit(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(b.abs())
}

/// What a viewport shows, and at which scale.
struct Sight<'a> {
    viewport: &'a Viewport,
    zone: ScaleZone,
}

impl Sight<'_> {
    /// Whether `unit` is the viewport's scale, or the one it was given before
    /// it was zoomed.
    fn is_at(&self, unit: f64) -> bool {
        let given = self.viewport.given_scale.map(|g| self.viewport.scale / g);
        same_unit(self.zone.paper_unit, unit)
            || given.is_some_and(|k| same_unit(self.zone.paper_unit * k, unit))
    }

    /// The scale an annotation of this paper unit reads as on the sheet.
    fn read_at(&self, unit: f64) -> f64 {
        self.zone.scale * self.zone.paper_unit / unit
    }

    /// Whether the annotation at `p` is seen: a layer frozen here is not.
    fn shows(&self, p: Point, layer: LayerId) -> bool {
        !self.viewport.is_frozen(layer) && self.zone.contains(p)
    }
}

impl Viewport {
    /// This view, reached by panning or zooming in `before`: a scale it takes
    /// so was not given to it, and the one that was is remembered.
    pub fn zoomed_from(mut self, before: &Viewport) -> Viewport {
        let given = before.given_scale.unwrap_or(before.scale);
        self.given_scale = (!same_scale(given, self.scale)).then_some(given);
        self
    }

    /// Give it the scale `scale`, the model point at its middle staying there.
    pub fn give_scale(&mut self, scale: f64) {
        (self.scale, self.given_scale) = (scale, None);
    }
}

impl Document {
    /// What the annotations of model space do when each of `changed` takes
    /// the place of the viewport of that id. The drawing is as before the
    /// change; the drawing's own switch (`zone_sizing`) is the caller's to
    /// ask.
    pub fn annotations_following(&self, changed: &[(ViewportId, Viewport)]) -> ZoneFollowing {
        let mut out = ZoneFollowing::default();
        let new = |id: ViewportId| changed.iter().find(|(i, _)| *i == id).map(|(_, v)| v);
        let moves: Vec<(Sight, Sight)> = (self.all_viewports())
            .filter_map(|(layout, id, old)| {
                let after = self.sight(layout, id, new(id)?)?;
                Some((self.sight(layout, id, old)?, after))
            })
            .collect();
        // Each viewport as it will be, with what it was if it changes.
        let after: Vec<(Option<Sight>, Sight)> = (self.all_viewports())
            .filter_map(|(layout, id, old)| match new(id) {
                Some(new) => Some((self.sight(layout, id, old), self.sight(layout, id, new)?)),
                None => Some((None, self.sight(layout, id, old)?)),
            })
            .collect();
        let tips = self.leader_tips();
        for object in self.objects().iter().filter(|o| o.layout.is_none()) {
            let Some(unit) = object.attrs.annotation_scale else {
                continue;
            };
            let begun = tips.get(&object.id).copied();
            let Some(p) = begun.or_else(|| begun_at(&object.entity)) else {
                continue;
            };
            let layer = object.attrs.layer;
            let follows = moves.iter().find(|(old, new)| {
                old.is_at(unit) && !new.is_at(unit) && (old.shows(p, layer) || new.shows(p, layer))
            });
            let Some((_, to)) = follows else {
                continue;
            };
            // A viewport that only now comes to that scale does not hold it:
            // of a 1:50 and a 1:100 enlarged together, the second takes its
            // own annotations to 1:50 and leaves the first one's to it.
            let holder = after.iter().find(|(was, s)| {
                s.is_at(unit) && s.shows(p, layer) && was.as_ref().is_none_or(|w| w.is_at(unit))
            });
            if let Some((_, holder)) = holder {
                out.hold(&holder.zone, holder.read_at(unit));
            } else if self.layer(layer).is_some_and(|l| l.locked) {
                out.locked += 1;
            } else if let Some(next) = resized(object, unit, to.zone.paper_unit) {
                out.resized.push(next);
                out.count(to.zone.scale);
            } else {
                out.fixed += 1;
            }
        }
        out
    }

    /// `None` for a viewport that shows nothing.
    fn sight<'a>(
        &self,
        layout: LayoutId,
        id: ViewportId,
        viewport: &'a Viewport,
    ) -> Option<Sight<'a>> {
        (viewport.on && viewport.is_valid()).then(|| Sight {
            viewport,
            zone: self.zone_of(layout, id, viewport),
        })
    }

    /// The arrowhead of the leader each text belongs to: the two were begun
    /// at one point, and go together.
    pub(super) fn leader_tips(&self) -> HashMap<EntityId, Point> {
        let leaders = self.objects().iter().filter_map(|o| match &o.entity {
            Entity::Leader(l) => Some((l.annotation?, *l.vertices.first()?)),
            _ => None,
        });
        leaders.collect()
    }
}

impl ZoneFollowing {
    fn count(&mut self, scale: f64) {
        match self.scales.iter_mut().find(|(s, _)| same_unit(*s, scale)) {
            Some((_, count)) => *count += 1,
            None => self.scales.push((scale, 1)),
        }
    }

    fn hold(&mut self, zone: &ScaleZone, scale: f64) {
        let layout = zone.layouts.first().cloned().unwrap_or_default();
        let same = |h: &&mut Held| h.layout == layout && same_unit(h.scale, scale);
        match self.held.iter_mut().find(same) {
            Some(held) => held.count += 1,
            None => self.held.push(Held {
                layout,
                scale,
                count: 1,
            }),
        }
    }
}

pub(super) fn resized(
    object: &Object,
    from: f64,
    to: f64,
) -> Option<(EntityId, Entity, Attributes)> {
    let entity = object.entity.at_paper_unit(from, to)?;
    let attrs = Attributes {
        annotation_scale: Some(to),
        ..object.attrs.clone()
    };
    Some((object.id, entity, attrs))
}

/// The point an annotation was begun at, which said what zone it is in.
pub(super) fn begun_at(entity: &Entity) -> Option<Point> {
    match entity {
        Entity::Text(t) => Some(t.position()),
        Entity::MText(t) => Some(t.insertion),
        Entity::Leader(l) => l.vertices.first().copied(),
        Entity::MLeader(m) => m.lines.first()?.first().copied(),
        Entity::Dimension(d) => Some(match &d.kind {
            DimKind::Linear { p1, .. } | DimKind::Angular { p1, .. } => *p1,
            DimKind::Radial { chord_point, .. } => *chord_point,
            DimKind::ArcLength { start, .. } => *start,
            DimKind::Ordinate { feature, .. } => *feature,
        }),
        _ => None,
    }
}

#[cfg(test)]
#[path = "zone_follow_tests.rs"]
mod tests;
