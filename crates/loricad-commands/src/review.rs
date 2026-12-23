//! What a step did to objects that carry a plugin's data, and the hook
//! through which the application asks the plugins about it. The command
//! library knows no plugins: it works out the effects and waits for the
//! [`Reviewer`]'s verdict (see "Plugin objects" in `docs/ARCHITECTURE.md`).

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use loricad_core::{Document, EntityId, ExtEntry};

use crate::{Action, Cancelled, Editor, Provenance};

/// What happened to one object that carries a plugin's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectKind {
    /// Its geometry or properties changed.
    Changed,
    /// It was erased. Its entry can no longer be read from the drawing.
    Erased,
    /// It is a copy, with the original's data.
    Copied,
    /// It took the place of an object erased in the same step, with its data:
    /// an item of an array that was laid out again.
    Replaced,
    /// The user changed the plugin's data on it.
    DataChanged,
}

/// One effect of a step, with the entry the plugin keeps on the object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    pub kind: EffectKind,
    pub id: EntityId,
    /// The original of a copy, or the object replaced. `None` for one copied
    /// from another drawing.
    pub from: Option<EntityId>,
    /// Its references are those to objects still in the drawing.
    pub entry: ExtEntry,
}

/// Effects by the plugin whose data the objects carry.
pub type Effects = BTreeMap<String, Vec<Effect>>;

/// A step that touched plugins' objects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepReview {
    /// The step's token in the history.
    pub token: u64,
    pub name: String,
    pub made_by: Provenance,
    pub effects: Effects,
}

/// How a review of a step came out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The step stands. The plugins in `reviewed` have dealt with it; the
    /// objects of any other keep the unreviewed mark.
    Stands { reviewed: Vec<String> },
    /// A plugin refused it, and it has been withdrawn.
    Refused,
}

/// Asks the plugins about a step. Called on the command's own thread, which
/// it may keep waiting as long as [`Editor::is_cancelled`] says no.
pub trait Reviewer: Send + Sync {
    fn review(&self, ed: &Editor, step: StepReview) -> Result<Verdict, Cancelled>;
}

/// The reviewer, as a command finds it in its [`Context`](crate::Context).
pub struct Reviews(pub Arc<dyn Reviewer>);

/// What the step `action` did to objects carrying plugin data, as `doc` is
/// after it.
pub(crate) fn effects(doc: &Document, action: &dyn Action) -> Effects {
    let mut effects = Effects::new();
    if !doc.has_ext() {
        return effects;
    }
    let (changes, copied) = (action.changes(), action.copied());
    let by_user: HashSet<(EntityId, String)> = action.data_changed().into_iter().collect();
    let mut note = |kind, id, from| {
        for (owner, entry) in doc.ext_on(id) {
            let entry = ExtEntry {
                refs: doc.live_refs(entry),
                ..entry.clone()
            };
            let its_data = kind == EffectKind::Changed
                && !by_user.is_empty()
                && by_user.contains(&(id, owner.to_owned()));
            effects.entry(owner.to_owned()).or_default().push(Effect {
                kind: if its_data {
                    EffectKind::DataChanged
                } else {
                    kind
                },
                id,
                from,
                entry,
            });
        }
    };
    for id in changes.changed.iter().filter(|id| doc.contains(**id)) {
        note(EffectKind::Changed, *id, None);
    }
    let removed: HashSet<EntityId> = changes.removed.iter().copied().collect();
    let mut replaced = HashSet::new();
    let mut seen = HashSet::new();
    for (from, copy) in &copied {
        if !doc.contains(*copy) || !seen.insert(*copy) {
            continue;
        }
        let takes_place = from.is_some_and(|f| removed.contains(&f) && replaced.insert(f));
        let kind = if takes_place {
            EffectKind::Replaced
        } else {
            EffectKind::Copied
        };
        note(kind, *copy, *from);
    }
    for id in changes.removed.iter().filter(|id| !replaced.contains(id)) {
        note(EffectKind::Erased, *id, None);
    }
    effects
}
