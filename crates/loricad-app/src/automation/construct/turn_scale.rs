//! The rotate and scale steps of `entities.construct` done in place: a
//! viewport's outline takes the viewport along, view and all, and scaled, the
//! annotations of its scale zone too.

use loricad_api::{ApiError, ErrorCode};
use loricad_commands::Transaction;
use loricad_core::{Entity, EntityId, Point};

use super::super::construct_support::refuse;
use super::Run;
use crate::viewport_frames::{record_scale, record_turn};

/// `entity` scaled, unless it is of a kind that cannot be.
pub(super) fn scaled(entity: &Entity, base: Point, factor: f64) -> Result<Entity, ApiError> {
    match entity.scale_refusal() {
        Some(why) => Err(refuse(ErrorCode::InvalidGeometry, why)),
        None => Ok(entity.scaled(base, factor)),
    }
}

impl Run {
    pub(super) fn new(zones_shown: bool) -> Self {
        Self {
            zones_shown,
            ..Self::default()
        }
    }

    /// Turn the targets by `angle` about `center`.
    pub(super) fn turn(
        &self,
        tx: &mut Transaction,
        targets: &[String],
        center: Point,
        angle: f64,
    ) -> Result<(), ApiError> {
        let sources = self.sources(tx, targets)?;
        let ids: Vec<EntityId> = sources.iter().map(|s| s.id).collect();
        record_turn(tx, "Modify", &ids, (center, angle), false);
        Ok(())
    }

    /// Scale the targets by `factor` about `base`, or none of them when one
    /// cannot be.
    pub(super) fn scale(
        &self,
        tx: &mut Transaction,
        targets: &[String],
        base: Point,
        factor: f64,
    ) -> Result<(), ApiError> {
        let sources = self.sources(tx, targets)?;
        for source in &sources {
            scaled(&source.entity, base, factor)?;
        }
        let ids: Vec<EntityId> = sources.iter().map(|s| s.id).collect();
        // Those that followed are among the changes the reply lists.
        record_scale(tx, &ids, (base, factor), false, self.zones_shown);
        Ok(())
    }
}
