//! Steps that touched objects carrying plugin data: noticing them, amending
//! or withdrawing one while its review is under way, and marking what no
//! plugin has looked at. Nothing here costs a drawing without plugin data
//! more than a comparison.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use loricad_core::EntityId;

use super::Session;
use crate::review::{effects, Effects, StepReview};
use crate::{Changes, EffectKind, Step, Transaction};

/// The entries a step marked unreviewed that had no mark before.
type Marks = Vec<(EntityId, String)>;

#[derive(Default)]
pub(super) struct Pending {
    /// Steps up to this token have been given out by `take_unreviewed_steps`.
    seen: u64,
    /// Newer ones a command has taken care of itself.
    by_commands: Vec<u64>,
    /// Steps being reviewed, with the marks to take off when it is over.
    open: Vec<(u64, Marks)>,
    /// The one a command is waiting on: withdrawn if the command is cancelled.
    waiting: Option<u64>,
    /// Objects carrying plugin data that an undo or redo touched.
    undone: BTreeMap<String, BTreeSet<EntityId>>,
}

/// Why more edits could not become part of a step.
#[derive(Debug, PartialEq, Eq)]
pub enum AmendError<E> {
    /// Something else has happened to the drawing since the step.
    Moved,
    /// The edit failed, or left the drawing invalid. The step is as it was.
    Edit(E),
    Invalid(String),
}

impl Session {
    /// What follows an undo or a redo.
    pub(super) fn stepped(&mut self, step: Option<Step>) -> Option<Step> {
        if let Some(step) = &step {
            self.revision += 1;
            self.note_undone(Some(step.changes.clone()));
            self.dirty.merge(step.changes.dirty());
        }
        self.debug_check();
        step
    }

    /// The steps made since this was last asked that touched objects carrying
    /// plugin data, oldest first, but for those a command had reviewed
    /// itself. Each object is marked unreviewed until
    /// [`end_review`](Self::end_review) says its plugin has dealt with it.
    pub fn take_unreviewed_steps(&mut self) -> Vec<StepReview> {
        let since = std::mem::replace(&mut self.reviews.seen, self.history.last_token());
        if since == self.reviews.seen {
            return Vec::new();
        }
        let handled = std::mem::take(&mut self.reviews.by_commands);
        if !self.document.has_ext() {
            return Vec::new();
        }
        let mut steps = self.reviews_after(since, None);
        steps.retain(|step| !handled.contains(&step.token));
        for step in &steps {
            self.open_review(step);
        }
        steps
    }

    fn reviews_after(&self, token: u64, maker: Option<&str>) -> Vec<StepReview> {
        let steps = self.history.after(token).into_iter();
        steps
            .map(|(info, action)| {
                let mut effects = effects(&self.document, &action.changes(), &action.copied());
                if let Some(maker) = maker {
                    effects.remove(maker);
                }
                StepReview {
                    token: info.token,
                    name: info.name,
                    made_by: info.provenance,
                    effects,
                }
            })
            .filter(|step| !step.effects.is_empty())
            .collect()
    }

    /// A transaction whose review the calling command waits for; `maker` is
    /// the plugin that made it, if one did.
    pub(crate) fn reviewed_transaction<T, E>(
        &mut self,
        name: &str,
        maker: Option<&str>,
        edit: impl FnOnce(&mut Transaction) -> Result<T, E>,
    ) -> Result<(T, Option<StepReview>), E> {
        let before = self.history.last_token();
        let value = self.transaction(name, edit)?;
        let token = self.history.last_token();
        if token == before || !self.document.has_ext() {
            return Ok((value, None));
        }
        self.reviews.by_commands.push(token);
        let step = self.reviews_after(before, maker).pop();
        if let Some(step) = &step {
            self.open_review(step);
            self.reviews.waiting = Some(token);
        }
        Ok((value, step))
    }

    fn open_review(&mut self, step: &StepReview) {
        let marks = self.mark(&step.effects);
        self.reviews.open.push((step.token, marks));
    }

    /// Mark the objects of `effects` unreviewed. An erased one is not there
    /// to be marked, so the objects it referred to are (its decorations).
    fn mark(&mut self, effects: &Effects) -> Marks {
        let mut marks = Marks::new();
        for (owner, list) in effects {
            for effect in list {
                let ids: Vec<EntityId> = match effect.kind {
                    EffectKind::Erased => effect.entry.refs.values().flatten().copied().collect(),
                    _ => vec![effect.id],
                };
                for id in ids {
                    if !self.document.is_unreviewed(id, owner)
                        && self.document_mut().mark_unreviewed(id, owner)
                    {
                        marks.push((id, owner.clone()));
                    }
                }
            }
        }
        marks
    }

    /// The review of the step `token` is over. The marks it put on objects of
    /// the plugins in `reviewed` come off; the rest stay.
    pub fn end_review(&mut self, token: u64, reviewed: &[String]) {
        if self.reviews.waiting == Some(token) {
            self.reviews.waiting = None;
        }
        let Some(at) = self.reviews.open.iter().position(|(t, _)| *t == token) else {
            return;
        };
        let (_, marks) = self.reviews.open.swap_remove(at);
        for (id, owner) in marks.iter().filter(|(_, owner)| reviewed.contains(owner)) {
            self.document_mut().clear_unreviewed(*id, owner);
        }
    }

    /// Make `edit`, by the plugin `owner`, part of the step `token`, if that
    /// is still the last thing that happened to the drawing: they are undone
    /// together. Other plugins are not asked about it, so their objects it
    /// touches are marked unreviewed.
    pub fn amend<T, E>(
        &mut self,
        token: u64,
        owner: &str,
        edit: impl FnOnce(&mut Transaction) -> Result<T, E>,
    ) -> Result<T, AmendError<E>> {
        if !self.history.is_latest(token) {
            return Err(AmendError::Moved);
        }
        let mut tx = Transaction::new(Arc::make_mut(&mut self.document));
        let value = match tx.run(edit) {
            Ok(value) => value,
            Err(error) => {
                tx.rollback();
                return Err(AmendError::Edit(error));
            }
        };
        let Some(mut batch) = tx.finish("Amend") else {
            return Ok(value);
        };
        if let Err(error) = self.document.validate() {
            batch.revert(self.document_mut());
            return Err(AmendError::Invalid(error.to_string()));
        }
        let mut others = effects(&self.document, &batch.changes(), &batch.copied());
        others.remove(owner);
        let changes = self.history.amend(batch);
        self.revision += 1;
        self.dirty.merge(changes.dirty());
        self.mark(&others);
        Ok(value)
    }

    /// Take the step `token` back as if it had never been made (there is
    /// nothing to redo), if it is still the last thing that happened.
    pub fn withdraw(&mut self, token: u64) -> bool {
        if !self.history.is_latest(token) {
            return false;
        }
        let changes = self.history.withdraw(Arc::make_mut(&mut self.document));
        if let Some(changes) = changes {
            self.revision += 1;
            self.dirty.merge(changes.dirty());
        }
        // Every object is as its plugin last saw it.
        let open = self.reviews.open.iter();
        let marks = open.filter(|(t, _)| *t == token).flat_map(|(_, m)| m);
        let owners: Vec<String> = marks.map(|(_, owner)| owner.clone()).collect();
        self.end_review(token, &owners);
        self.debug_check();
        true
    }

    /// Whether a command is waiting for the review of its edit.
    pub fn awaits_review(&self) -> bool {
        self.reviews.waiting.is_some()
    }

    /// The command waiting for a review was cancelled: its edit goes too.
    pub(crate) fn cancel_review(&mut self) {
        if let Some(token) = self.reviews.waiting.take() {
            if !self.withdraw(token) {
                self.end_review(token, &[]);
            }
        }
    }

    /// The command waiting for a review broke: the edit stands, unreviewed.
    pub(crate) fn forget_review(&mut self) {
        if let Some(token) = self.reviews.waiting.take() {
            self.end_review(token, &[]);
        }
    }

    /// Called on both sides of an undo or redo: what it takes away has its
    /// data before, and what it brings back after.
    pub(super) fn note_undone(&mut self, changes: Option<Changes>) {
        let Some(changes) = changes.filter(|_| self.document.has_ext()) else {
            return;
        };
        let ids = (changes.added.iter())
            .chain(&changes.removed)
            .chain(&changes.changed);
        for id in ids {
            for (owner, _) in self.document.ext_on(*id) {
                let undone = self.reviews.undone.entry(owner.to_owned());
                undone.or_default().insert(*id);
            }
        }
    }

    /// The objects carrying plugin data that undo and redo touched since this
    /// was last asked, by plugin.
    pub fn take_undone(&mut self) -> BTreeMap<String, BTreeSet<EntityId>> {
        std::mem::take(&mut self.reviews.undone)
    }
}

#[cfg(test)]
mod tests;
