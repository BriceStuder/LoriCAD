//! Annotations given the scale of the zone they lie in, because the user asked
//! for it: one moved from a plan into a detail, or one from before there were
//! zones. Nothing does this by itself (see `zone_follow`).

use std::collections::HashSet;

use super::zone_follow::{begun_at, resized, same_unit};
use super::{is_annotation, ScaleZone};
use crate::{Attributes, Document, Entity, EntityId, Object};

/// What the size of an annotation that keeps no scale stands for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnscaledSize {
    /// Its size in the drawing, already right for its zone: 125 at 1:50.
    #[default]
    Drawing,
    /// The size wanted on paper: 2.5.
    Paper,
}

/// An annotation that takes the scale of its zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    pub id: EntityId,
    /// At its new size; `None` when only its scale was not known.
    pub entity: Option<Entity>,
    pub attrs: Attributes,
    /// The zone's scale, as it reads on the paper.
    pub scale: f64,
}

/// What becomes of the annotations chosen, each counted once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZoneFitting {
    pub fitted: Vec<Fitted>,
    /// How many are at their zone's scale already.
    pub already: usize,
    /// How many are in no zone.
    pub outside: usize,
    /// How many are on a locked layer.
    pub locked: usize,
    /// How many cannot be made at another size.
    pub fixed: usize,
    /// How many dimensions that keep no scale have an overall scale that is
    /// not their zone's: kept as it is, their style would soon undo it.
    pub off_scale: usize,
    /// How many of all these keep no scale and could take their zone's.
    pub unscaled: usize,
    /// Whether what those become depends on the `UnscaledSize`.
    pub unsure: bool,
}

impl ZoneFitting {
    /// How many annotations were chosen.
    pub fn count(&self) -> usize {
        let left = self.already + self.outside + self.locked + self.fixed + self.off_scale;
        self.fitted.len() + left
    }
}

impl Document {
    /// The annotations among `ids` at the scale of the zone each is in, as
    /// large on paper as they were. Other objects are passed over. A leader
    /// and its text go together, whichever was chosen.
    pub fn annotations_fitted(&self, ids: &[EntityId], unscaled: UnscaledSize) -> ZoneFitting {
        let mut out = ZoneFitting::default();
        let chosen = self.with_leader_partners(ids);
        let (zones, tips) = (self.zones_here(), self.leader_tips());
        let model = self.objects().iter().filter(|o| o.layout.is_none());
        for object in model.filter(|o| chosen.contains(&o.id) && is_annotation(&o.entity)) {
            let begun = tips.get(&object.id).copied();
            let begun = begun.or_else(|| begun_at(&object.entity));
            let Some(zone) = begun.and_then(|p| self.zone_at(&zones, p)) else {
                out.outside += 1;
                continue;
            };
            let unit = zone.paper_unit;
            let kept = object.attrs.annotation_scale;
            if kept.is_some_and(|k| same_unit(k, unit)) {
                out.already += 1;
                continue;
            }
            if self.layer(object.attrs.layer).is_some_and(|l| l.locked) {
                out.locked += 1;
                continue;
            }
            // A dimension says itself what scale it was made for.
            let overall = match &object.entity {
                Entity::Dimension(d) => Some(d.style.scale),
                _ => None,
            };
            let right = overall.is_some_and(|s| same_unit(s, unit));
            if kept.is_none() {
                out.unscaled += 1;
                out.unsure |= !right && !same_unit(unit, 1.0);
            }
            let from = match (kept, unscaled) {
                (Some(kept), _) => Some(kept),
                (None, _) if right => None,
                (None, UnscaledSize::Paper) => Some(1.0),
                (None, UnscaledSize::Drawing) if overall.is_none() => None,
                (None, UnscaledSize::Drawing) => {
                    out.off_scale += 1;
                    continue;
                }
            };
            match fitted(object, from, zone) {
                Some(next) => out.fitted.push(next),
                None => out.fixed += 1,
            }
        }
        out
    }

    /// `ids`, with the text of each leader among them and the leader of each
    /// text.
    fn with_leader_partners(&self, ids: &[EntityId]) -> HashSet<EntityId> {
        let chosen: HashSet<EntityId> = ids.iter().copied().collect();
        let mut all = chosen.clone();
        for object in self.objects() {
            if let Entity::Leader(l) = &object.entity {
                let pair = l.annotation.map(|text| [object.id, text]);
                if let Some(pair) = pair.filter(|p| p.iter().any(|id| chosen.contains(id))) {
                    all.extend(pair);
                }
            }
        }
        all
    }
}

/// `object` at the scale of `zone`, resized from the paper unit `from`, or as
/// large as it is without one. `None` when it cannot be resized.
fn fitted(object: &Object, from: Option<f64>, zone: &ScaleZone) -> Option<Fitted> {
    let unit = zone.paper_unit;
    let (entity, attrs) = match from {
        Some(from) => {
            let (_, entity, attrs) = resized(object, from, unit)?;
            (Some(entity), attrs)
        }
        None => {
            let mut attrs = object.attrs.clone();
            attrs.annotation_scale = Some(unit);
            (None, attrs)
        }
    };
    Some(Fitted {
        id: object.id,
        entity,
        attrs,
        scale: zone.scale,
    })
}

#[cfg(test)]
#[path = "zone_fit_tests.rs"]
mod tests;
