//! Changing one parameter or action of a dynamic block's schema, as the
//! Block Editor's Properties palette does after one is picked, and deleting
//! one. Each returns the new schema and leaves this one alone, so the caller
//! can swap it in as one undo step.

use super::dynamic::{ActionId, DynamicBlock, DynamicParameter, ParameterId};

/// A parameter or an action of a schema: what a click in the Block Editor
/// picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicItem {
    Parameter(ParameterId),
    Action(ActionId),
}

/// One field of a parameter the palette edits.
#[derive(Clone, Debug, PartialEq)]
pub enum ParameterEdit {
    /// The identifier; not empty and not another parameter's.
    Name(String),
    /// What the Properties palette of an insert calls it.
    Label(String),
    Description(String),
    Show(bool),
    /// 0 or 1: an insert has one grip at most (see `grip_point`).
    Grips(u8),
}

/// One field of an action the palette edits.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionEdit {
    /// The identifier; not empty and not another action's.
    Name(String),
    /// Finite and positive; only for a Move or a Stretch.
    Multiplier(f64),
    /// Radians; only for a Move or a Stretch.
    AngleOffset(f64),
}

impl DynamicBlock {
    pub fn parameter(&self, id: ParameterId) -> Option<&DynamicParameter> {
        self.parameters.iter().find(|p| p.id == id)
    }

    pub fn action(&self, id: ActionId) -> Option<&super::dynamic::DynamicAction> {
        self.actions.iter().find(|a| a.id == id)
    }

    /// Whether the schema still has `item`.
    pub fn contains(&self, item: DynamicItem) -> bool {
        match item {
            DynamicItem::Parameter(id) => self.parameter(id).is_some(),
            DynamicItem::Action(id) => self.action(id).is_some(),
        }
    }

    /// This schema with `edit` made to parameter `id`; `None` when there is
    /// no such parameter, the edit would change nothing, or it is refused
    /// (an empty or taken name, more than one grip).
    pub fn with_parameter_edit(
        &self,
        id: ParameterId,
        edit: ParameterEdit,
    ) -> Option<DynamicBlock> {
        let mut next = self.clone();
        let p = next.parameters.iter_mut().find(|p| p.id == id)?;
        match edit {
            ParameterEdit::Name(name) => {
                let name = name.trim().to_owned();
                if name.is_empty() || self.parameters.iter().any(|o| o.id != id && o.name == name) {
                    return None;
                }
                p.name = name;
            }
            ParameterEdit::Label(label) => p.label = label.trim().to_owned(),
            ParameterEdit::Description(text) => p.description = text,
            ParameterEdit::Show(show) => p.show = show,
            ParameterEdit::Grips(grips) if grips <= 1 => p.grips = grips,
            ParameterEdit::Grips(_) => return None,
        }
        (next != *self).then_some(next)
    }

    /// This schema with `edit` made to action `id`; `None` when there is no
    /// such action, the edit does not apply to its kind, would change
    /// nothing, or is refused (an empty or taken name, a multiplier that is
    /// not finite and positive, an angle that is not finite).
    pub fn with_action_edit(&self, id: ActionId, edit: ActionEdit) -> Option<DynamicBlock> {
        use super::dynamic::DynamicActionKind::{Move, Stretch};
        let mut next = self.clone();
        let a = next.actions.iter_mut().find(|a| a.id == id)?;
        match (edit, &mut a.kind) {
            (ActionEdit::Name(name), _) => {
                let name = name.trim().to_owned();
                if name.is_empty() || self.actions.iter().any(|o| o.id != id && o.name == name) {
                    return None;
                }
                a.name = name;
            }
            (ActionEdit::Multiplier(v), Move { multiplier, .. } | Stretch { multiplier, .. })
                if v.is_finite() && v > 0.0 =>
            {
                *multiplier = v
            }
            (
                ActionEdit::AngleOffset(v),
                Move { angle_offset, .. } | Stretch { angle_offset, .. },
            ) if v.is_finite() => *angle_offset = v,
            _ => return None,
        }
        (next != *self).then_some(next)
    }

    /// This schema without `item`. Deleting a parameter takes the actions
    /// that follow it too, as they would have nothing to follow. `None` when
    /// the schema has no such item.
    pub fn without(&self, item: DynamicItem) -> Option<DynamicBlock> {
        if !self.contains(item) {
            return None;
        }
        let mut next = self.clone();
        match item {
            DynamicItem::Parameter(id) => {
                next.parameters.retain(|p| p.id != id);
                next.actions.retain(|a| a.parameter != id);
            }
            DynamicItem::Action(id) => next.actions.retain(|a| a.id != id),
        }
        Some(next)
    }
}
