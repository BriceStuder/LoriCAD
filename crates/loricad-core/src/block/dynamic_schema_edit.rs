//! Changing one parameter or action of a dynamic block's schema, as the
//! Block Editor's Properties palette does after one is picked, and deleting
//! one. Each returns the new schema and leaves this one alone, so the caller
//! can swap it in as one undo step.

use super::dynamic::{
    ActionId, DynamicActionKind, DynamicBlock, DynamicParameter, DynamicParameterKind,
    DynamicValueSet, ParameterId,
};
use crate::{Bounds, Point};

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
    /// The values the parameter takes: a linear or rotation parameter's, a
    /// polar parameter's distances, an XY parameter's horizontal ones. The
    /// others have no set to change.
    ValueSet(DynamicValueSet),
}

/// A point of a parameter or action that can be moved: where it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// A line's start or base, or the location of a point, visibility or
    /// lookup parameter.
    Start,
    /// A line's end; a rotation's radius.
    End,
    /// A corner of a stretch's frame: 0 is the lower left, then anticlockwise.
    Corner(u8),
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
            ParameterEdit::ValueSet(mut set) => {
                // A list always holds the value of the block as drawn.
                if let (DynamicValueSet::List(values), Some(default)) =
                    (&mut set, p.default_value())
                {
                    if !values.iter().any(|v| (v - default).abs() <= 1e-9) {
                        values.push(default);
                        values.sort_by(f64::total_cmp);
                    }
                }
                if !set.is_valid() {
                    return None;
                }
                *primary_set(&mut p.kind)? = set;
            }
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

    /// The points of `item` that can be moved, in drawing coordinates.
    pub fn handles(&self, item: DynamicItem) -> Vec<(Handle, Point)> {
        match item {
            DynamicItem::Parameter(id) => self
                .parameter(id)
                .map_or_else(Vec::new, |p| kind_points(&p.kind)),
            DynamicItem::Action(id) => match self.action(id).map(|a| &a.kind) {
                Some(DynamicActionKind::Stretch { frame, .. }) => (0..4)
                    .map(|i| (Handle::Corner(i), corner(frame, i)))
                    .collect(),
                _ => Vec::new(),
            },
        }
    }

    /// This schema with `handle` of `item` moved to `to`; `None` when the
    /// item has no such handle, `to` is not finite, the move would leave the
    /// parameter without a length (or a rotation without a radius) or the
    /// frame without an area, or it changes nothing.
    pub fn with_handle_moved(
        &self,
        item: DynamicItem,
        handle: Handle,
        to: Point,
    ) -> Option<DynamicBlock> {
        if !(to.x.is_finite() && to.y.is_finite()) {
            return None;
        }
        let mut next = self.clone();
        match item {
            DynamicItem::Parameter(id) => {
                let p = next.parameters.iter_mut().find(|p| p.id == id)?;
                move_point(&mut p.kind, handle, to)?;
                if p.is_degenerate() {
                    return None;
                }
            }
            DynamicItem::Action(id) => {
                let a = next.actions.iter_mut().find(|a| a.id == id)?;
                let DynamicActionKind::Stretch { frame, .. } = &mut a.kind else {
                    return None;
                };
                let Handle::Corner(i) = handle else {
                    return None;
                };
                let moved = Bounds::from_points(corner(frame, (i + 2) % 4), to);
                if moved.max.x - moved.min.x <= 1e-9 || moved.max.y - moved.min.y <= 1e-9 {
                    return None;
                }
                *frame = moved;
            }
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

/// Corner `i` of `frame`: lower left, lower right, upper right, upper left.
fn corner(frame: &Bounds, i: u8) -> Point {
    match i % 4 {
        0 => frame.min,
        1 => Point::new(frame.max.x, frame.min.y),
        2 => frame.max,
        _ => Point::new(frame.min.x, frame.max.y),
    }
}

/// The set a parameter's Properties row edits, if its kind has one.
fn primary_set(kind: &mut DynamicParameterKind) -> Option<&mut DynamicValueSet> {
    match kind {
        DynamicParameterKind::Linear { value_set, .. }
        | DynamicParameterKind::Rotation { value_set, .. } => Some(value_set),
        DynamicParameterKind::Polar { distance_set, .. } => Some(distance_set),
        DynamicParameterKind::Xy { x_set, .. } => Some(x_set),
        _ => None,
    }
}

fn kind_points(kind: &DynamicParameterKind) -> Vec<(Handle, Point)> {
    match kind {
        DynamicParameterKind::Linear { start, end, .. }
        | DynamicParameterKind::Flip {
            base: start, end, ..
        }
        | DynamicParameterKind::Polar {
            base: start, end, ..
        }
        | DynamicParameterKind::Xy {
            base: start, end, ..
        } => vec![(Handle::Start, *start), (Handle::End, *end)],
        DynamicParameterKind::Rotation { base, radius, .. } => vec![
            (Handle::Start, *base),
            (Handle::End, Point::new(base.x + radius, base.y)),
        ],
        DynamicParameterKind::Point { position }
        | DynamicParameterKind::Visibility { position, .. }
        | DynamicParameterKind::Lookup { position, .. } => vec![(Handle::Start, *position)],
    }
}

/// Move one point of `kind`; a rotation's `End` sets its radius to the
/// distance from its base. `None` when the kind has no such handle.
fn move_point(kind: &mut DynamicParameterKind, handle: Handle, to: Point) -> Option<()> {
    match (kind, handle) {
        (
            DynamicParameterKind::Linear { start: at, .. }
            | DynamicParameterKind::Flip { base: at, .. }
            | DynamicParameterKind::Polar { base: at, .. }
            | DynamicParameterKind::Xy { base: at, .. }
            | DynamicParameterKind::Rotation { base: at, .. }
            | DynamicParameterKind::Point { position: at }
            | DynamicParameterKind::Visibility { position: at, .. }
            | DynamicParameterKind::Lookup { position: at, .. },
            Handle::Start,
        )
        | (
            DynamicParameterKind::Linear { end: at, .. }
            | DynamicParameterKind::Flip { end: at, .. }
            | DynamicParameterKind::Polar { end: at, .. }
            | DynamicParameterKind::Xy { end: at, .. },
            Handle::End,
        ) => *at = to,
        (DynamicParameterKind::Rotation { base, radius, .. }, Handle::End) => {
            *radius = (to.x - base.x).hypot(to.y - base.y);
        }
        _ => return None,
    }
    Some(())
}
