//! Lines under, over and through the text, and where a stack sits on its
//! line.

use super::items::{CharState, Elem};
use super::{Decoration, DecorationKind, TextLayout, EPS};

/// How far the stacks of a line reach.
#[derive(Clone, Copy, Default)]
pub(super) struct Reach {
    /// Above the baseline, to the top of the highest upper part; 0 with no
    /// stack.
    pub up: f64,
    /// Below the baseline, to the baseline of the lowest lower part.
    pub down: f64,
    /// Below the baseline, to the descenders of that lower part.
    pub descent: f64,
}

/// How far above the line's baseline that of a stack's lower part is: `\A`
/// sets the stack against the tallest text on the line, or with none against
/// its own height.
pub(super) fn stack_lift(line: &[Elem], states: &[CharState], tall: f64, state: usize) -> f64 {
    let beside = line
        .iter()
        .filter_map(|e| match e {
            Elem::Cluster(c) if !c.unit && !c.space => Some(states[c.state].height),
            _ => None,
        })
        .reduce(f64::max)
        .unwrap_or(states[state].height);
    match states[state].align {
        0 => 0.0,
        2 => beside - tall,
        _ => (beside - tall) / 2.0,
    }
}

/// How far the stacks of `line` reach from its baseline; `descent` is that of
/// the font, as a share of the text height.
pub(super) fn reach(line: &[Elem], states: &[CharState], descent: f64) -> Reach {
    let mut out = Reach::default();
    for elem in line {
        if let Elem::Cluster(c) = elem {
            if c.unit {
                let lift = stack_lift(line, states, c.tall, c.state);
                out.up = out.up.max(lift + c.tall);
                out.down = out.down.max(-lift);
                out.descent = out.descent.max(descent * states[c.state].height - lift);
            }
        }
    }
    out
}

/// Add a line under, over or through `x0..x1`, joining it to one just before.
pub(super) fn decorate(out: &mut TextLayout, s: &CharState, x0: f64, x1: f64, baseline: f64) {
    let h = s.height;
    let wanted = [
        (s.underline, DecorationKind::Underline, baseline - 0.15 * h),
        (s.overline, DecorationKind::Overline, baseline + 1.2 * h),
        (s.strike, DecorationKind::Strike, baseline + 0.4 * h),
    ];
    for (on, kind, y) in wanted {
        if !on || x1 <= x0 {
            continue;
        }
        let thickness = 0.06 * h;
        let joined = out.decorations.iter_mut().rev().take(3).find(|d| {
            d.kind == kind
                && (d.y - y).abs() < EPS
                && (d.thickness - thickness).abs() < EPS
                && d.color == s.color
                && (d.x1 - x0).abs() < EPS
        });
        match joined {
            Some(d) => d.x1 = x1,
            None => out.decorations.push(Decoration {
                kind,
                x0,
                x1,
                y,
                thickness,
                color: s.color,
            }),
        }
    }
}
