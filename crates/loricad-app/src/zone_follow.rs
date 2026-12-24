//! A viewport given another scale, and the annotations made in its scale zone
//! resized with it in the same undo step. The scale list, the Properties
//! panel and VPSCALE come here; which annotations follow is
//! `Document::annotations_following`. Panning or zooming a viewport is not
//! giving it a scale.

use loricad_commands::{ModifyAttributes, ModifyEntities, Transaction, Wording};
use loricad_core::{same_scale, scale_label, Document, Entity, EntityId, Viewport, ZoneFollowing};
use loricad_ui::key;

use crate::state::AppState;

/// Apply `changes` within a transaction. Where they give viewports another
/// scale, the annotations follow, if the drawing sizes them by zone and the
/// zones are shown. Returns what to say of it.
pub(crate) fn modify(
    tx: &mut Transaction,
    name: &str,
    changes: Vec<(EntityId, Entity)>,
    zones_shown: bool,
) -> Vec<Wording> {
    let document = tx.document();
    let rescaled = rescaled(document, &changes);
    let mut said = Vec::new();
    let mut following = ZoneFollowing::default();
    if let (Some((id, first)), Some(true)) = (rescaled.first(), document.zone_sizing()) {
        following = document.annotations_following(&rescaled);
        let sheet = document.object(*id).and_then(|o| o.layout);
        let real_size = sheet.map_or(1.0, |l| document.viewport_real_size(l));
        let scale = scale_label(first.scale / real_size);
        if zones_shown {
            said = report(&following, &scale);
        } else {
            let kept = following.resized.len();
            if kept > 0 {
                said.push(Wording::count(
                    kept,
                    key!("%{count} annotation keeps its size: the scale zones are hidden."),
                    key!("%{count} annotations keep their size: the scale zones are hidden."),
                ));
            }
            following.resized.clear();
        }
    }
    tx.perform(ModifyEntities::new(name, changes));
    if !following.resized.is_empty() {
        let (entities, attrs) = (following.resized.into_iter())
            .map(|(id, entity, attrs)| ((id, entity), (id, attrs)))
            .unzip();
        tx.perform(ModifyEntities::new(name, entities));
        tx.perform(ModifyAttributes::new(name, attrs));
    }
    said
}

/// The viewports among `changes` given a scale: another than theirs, or that
/// which zooming had taken them to.
fn rescaled(document: &Document, changes: &[(EntityId, Entity)]) -> Vec<(EntityId, Viewport)> {
    let new = changes.iter().filter_map(|(id, entity)| match entity {
        Entity::Viewport(new) => Some((*id, (**new).clone())),
        _ => None,
    });
    new.filter(|(id, new)| {
        let old = document.viewport(*id);
        old.is_some_and(|old| {
            !same_scale(old.scale, new.scale) || old.given_scale != new.given_scale
        })
    })
    .collect()
}

/// What became of the annotations: how many follow, and why others do not.
fn report(following: &ZoneFollowing, scale: &str) -> Vec<Wording> {
    let mut said = Vec::new();
    said.extend(resized(following.resized.len(), scale));
    for held in &following.held {
        said.extend(counted(
            held.count,
            key!("%{count} annotation unchanged: still shown at %{scale} in %{layout}."),
            key!("%{count} annotations unchanged: still shown at %{scale} in %{layout}."),
            &[
                ("scale", &scale_label(held.scale)),
                ("layout", &held.layout),
            ],
        ));
    }
    said.extend(left(following.locked, following.fixed));
    said
}

/// A line that counts annotations, or nothing for none.
pub(crate) fn counted(
    count: usize,
    one: &str,
    many: &str,
    values: &[(&str, &str)],
) -> Option<Wording> {
    let mut line = Wording::count(count, one, many);
    let values = values.iter();
    line.values
        .extend(values.map(|(k, v)| ((*k).to_owned(), (*v).to_owned())));
    (count > 0).then_some(line)
}

pub(crate) fn resized(count: usize, scale: &str) -> Option<Wording> {
    counted(
        count,
        key!("%{count} annotation resized for %{scale}."),
        key!("%{count} annotations resized for %{scale}."),
        &[("scale", scale)],
    )
}

/// Those that could not be resized: on a locked layer, or of a fixed size.
pub(crate) fn left(locked: usize, fixed: usize) -> impl Iterator<Item = Wording> {
    let locked = counted(
        locked,
        key!("%{count} annotation unchanged: its layer is locked."),
        key!("%{count} annotations unchanged: their layer is locked."),
        &[],
    );
    let fixed = counted(
        fixed,
        key!("%{count} annotation unchanged: its size cannot be changed."),
        key!("%{count} annotations unchanged: their size cannot be changed."),
        &[],
    );
    locked.into_iter().chain(fixed)
}

impl AppState {
    /// Replace objects as one undo step, annotations following the viewports
    /// it gives another scale.
    pub(crate) fn modify_rescaling(&mut self, name: &str, changes: Vec<(EntityId, Entity)>) {
        let shown = self.settings.show_scale_zones;
        let session = &mut self.docs[self.active].session;
        if rescaled(session.document(), &changes).is_empty() {
            session.perform(ModifyEntities::new(name, changes));
            return;
        }
        let said = session.transaction(name, |tx| {
            Ok::<_, std::convert::Infallible>(modify(tx, name, changes, shown))
        });
        for line in said.unwrap_or_default() {
            self.cmdline.say(line);
        }
    }
}

#[cfg(test)]
#[path = "zone_follow_tests.rs"]
mod tests;
