//! An annotation made again for another scale: its sizes change, and what it
//! points at or measures stays where it is.

use super::same_scale;
use crate::{Dimension, Entity, Leader, MLeader, SingleLineText, TextAlignmentMode};

impl Entity {
    /// The annotation with every size it has taken from the paper unit `from`
    /// to `to` (see `Attributes::annotation_scale`), so that it is as large on
    /// paper as it was. Its sizes are multiplied, not worked out again from
    /// its style, so what was changed by hand stays changed. `None` for what
    /// cannot be: a text aligned between two points, whose height comes from
    /// them, one that cannot be scaled, and what is no annotation.
    pub fn at_paper_unit(&self, from: f64, to: f64) -> Option<Entity> {
        let factor = to / from;
        if !(factor.is_finite() && factor > 0.0) || self.scale_refusal().is_some() {
            return None;
        }
        Some(match self {
            Entity::Text(t) => Entity::Text(Box::new(text(t, factor)?)),
            Entity::MText(t) => Entity::MText(Box::new(t.scaled(t.insertion, factor))),
            Entity::Dimension(d) => {
                let mut d: Dimension = (**d).clone();
                // Exactly the zone's when it was, as the style is compared.
                d.style.scale = match same_scale(d.style.scale, from) {
                    true => to,
                    false => d.style.scale * factor,
                };
                Entity::Dimension(Box::new(d))
            }
            Entity::Leader(l) => Entity::Leader(Box::new(Leader {
                arrow_size: l.arrow_size * factor,
                annotation_size: (l.annotation_size.0 * factor, l.annotation_size.1 * factor),
                ..(**l).clone()
            })),
            // The landing and the text grow from where the lines end.
            Entity::MLeader(m) => Entity::MLeader(Box::new(MLeader {
                lines: m.lines.clone(),
                ..m.scaled(m.landing_start()?, factor)
            })),
            _ => return None,
        })
    }
}

fn text(t: &SingleLineText, factor: f64) -> Option<SingleLineText> {
    let mut t = t.clone();
    match t.alignment.map(|a| a.mode) {
        Some(TextAlignmentMode::Align) => return None,
        // It still fills the length between its two points.
        Some(TextAlignmentMode::Fit) => t.placement.width_factor /= factor,
        None => {}
    }
    t.placement.height *= factor;
    Some(t)
}
