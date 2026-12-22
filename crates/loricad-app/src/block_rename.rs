//! Renaming a block of the drawing, or changing its unit, from the Content
//! Manager's "This drawing". Only the definition changes, so every insert
//! of the block follows, in the drawing and inside other blocks (see
//! `Document::renamed_block` and `Document::block_in_unit`).

use loricad_commands::{ModifyEntities, SetBlocks, Transaction};
use loricad_core::block::Redefinition;
use loricad_core::{BlockId, InsertUnits};
use loricad_ui::key;

use crate::state::AppState;

const STEP: &str = "Rename block";
const UNIT_STEP: &str = "Block unit";

/// What [`AppState::set_block_units`] did, by the blocks' names. A block that
/// was in the unit already is in none of them.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct UnitChange {
    pub changed: Vec<String>,
    /// External references, whose unit is their source's.
    pub xrefs: usize,
    /// Blocks refused for another reason (a construction line inside).
    pub refused: Vec<String>,
}

impl AppState {
    /// Renames block `id` of the active drawing to `name`, in one undo step.
    /// Returns its old name (`None` when the name is unchanged), or why it
    /// was refused (the drawing is then left as it was).
    pub(crate) fn rename_block(
        &mut self,
        id: BlockId,
        name: &str,
    ) -> Result<Option<String>, String> {
        let name = name.trim();
        if self.in_block_editor() {
            return Err("Close the Block Editor before changing a block.".to_owned());
        }
        let old = match self.session().document().block(id) {
            Some(block) if block.name == name => return Ok(None),
            Some(block) => block.name.clone(),
            None => return Err("That block is no longer in the drawing.".to_owned()),
        };
        // A command working on the block would hold its old record.
        self.interrupt_command();
        let change = self.session().document().renamed_block(id, name)?;
        self.record_block_change(STEP, change);
        Ok(Some(old))
    }

    /// Puts the blocks `ids` of the active drawing in `unit`, in one undo
    /// step. Inserts already placed keep their size. A block that cannot be
    /// changed is left out and the others are done; an error is why nothing
    /// could be.
    pub(crate) fn set_block_units(
        &mut self,
        ids: &[BlockId],
        unit: InsertUnits,
    ) -> Result<UnitChange, String> {
        if self.in_block_editor() {
            return Err(key!("Close the Block Editor before changing a block.").to_owned());
        }
        let doc = self.session().document();
        if ids.iter().all(|id| doc.block(*id).is_none()) {
            return Err(key!("That block is no longer in the drawing.").to_owned());
        }
        // Nothing to do must not stop the command that is running.
        if ids
            .iter()
            .all(|id| doc.block(*id).is_none_or(|b| b.unit == unit))
        {
            return Ok(UnitChange::default());
        }
        self.interrupt_command();
        let session = &mut self.docs[self.active].session;
        let done = session.transaction(UNIT_STEP, |tx| {
            let mut done = UnitChange::default();
            let mut why = None;
            for id in ids {
                let doc = tx.document();
                let Some(block) = doc.block(*id).filter(|b| b.unit != unit) else {
                    continue;
                };
                let name = block.name.clone();
                match doc.block_in_unit(*id, unit) {
                    Ok(change) => {
                        done.changed.push(name);
                        perform(tx, UNIT_STEP, change);
                    }
                    Err(error) => {
                        if doc.is_xref_block(*id) {
                            done.xrefs += 1;
                        } else {
                            done.refused.push(name);
                        }
                        why.get_or_insert(error);
                    }
                }
            }
            match why {
                Some(why) if done.changed.is_empty() => Err(why),
                _ => Ok(done),
            }
        })?;
        Ok(done)
    }

    /// The new block table and the inserts that follow it, as one undo step.
    fn record_block_change(&mut self, step: &'static str, change: Redefinition) {
        let session = &mut self.docs[self.active].session;
        let _ = session.transaction(step, |tx| {
            perform(tx, step, change);
            Ok::<(), ()>(())
        });
    }
}

/// Makes `change` in the drawing `tx` works on.
fn perform(tx: &mut Transaction, step: &str, change: Redefinition) {
    tx.perform(SetBlocks::new(step, change.blocks));
    if !change.objects.is_empty() {
        tx.perform(ModifyEntities::new(step, change.objects));
    }
}

#[cfg(test)]
#[path = "block_rename_tests.rs"]
mod tests;
