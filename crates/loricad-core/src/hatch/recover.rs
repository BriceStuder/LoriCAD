//! The definition a pattern hatch was drawn from, worked back from its final
//! lines (the Content Manager's "This drawing" lists the patterns a drawing
//! uses, and can add them to the library). It undoes what
//! [`HatchPattern::from_definition`] does: the angle, the scale and the
//! origin.

use super::catalog::{PatternDef, PatternDefLine};
use super::{HatchPattern, PatternType};

fn turned(v: [f64; 2], angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// `x` without the noise the sums leave (`0.12500000000000003`), so the
/// `.pat` text written from it reads as typed.
fn tidy(x: f64) -> f64 {
    let r = (x * 1e9).round() / 1e9;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

impl HatchPattern {
    /// The definition this named pattern was drawn from, in the drawing's
    /// unit (`metric` is the drawing's `MEASUREMENT`), with no description.
    /// The origin a drawing read from a file does not always say is left
    /// out: the lines are moved together so the first starts at 0,0, which
    /// draws the same pattern. `None` for a user-defined pattern (plain
    /// parallel lines, no definition) or one without lines.
    pub fn definition(&self, metric: bool) -> Option<PatternDef> {
        let (a, s) = (self.angle, self.scale_or_spacing);
        let usable = self.pattern_type != PatternType::UserDefined
            && !self.lines.is_empty()
            && s.is_finite()
            && s > 0.0
            && a.is_finite();
        if !usable {
            return None;
        }
        let o = self.origin;
        let mut lines: Vec<PatternDefLine> = self
            .lines
            .iter()
            .map(|l| {
                let own = l.angle - a;
                let step = turned([l.offset[0] / s, l.offset[1] / s], -a);
                let delta = turned(step, -own);
                let base = turned([(l.base.x - o.x) / s, (l.base.y - o.y) / s], -a);
                PatternDefLine {
                    angle: own.to_degrees().rem_euclid(360.0),
                    origin: (base[0], base[1]),
                    delta: (delta[0], delta[1]),
                    dashes: l.dashes.iter().map(|d| d / s).collect(),
                }
            })
            .collect();
        let first = lines[0].origin;
        for l in &mut lines {
            l.angle = tidy(l.angle).rem_euclid(360.0);
            l.origin = (tidy(l.origin.0 - first.0), tidy(l.origin.1 - first.1));
            l.delta = (tidy(l.delta.0), tidy(l.delta.1));
            l.dashes = l.dashes.iter().map(|d| tidy(*d)).collect();
        }
        Some(PatternDef {
            name: self.name.clone(),
            description: String::new(),
            lines,
            metric,
        })
    }
}

impl PatternDef {
    /// Whether `other` draws the same pattern as this one, its unit taken
    /// into account: the same lines, in the same order, moved together by
    /// at most one shift (where the pattern starts does not change it).
    /// Names and descriptions are not compared.
    pub fn same_lines(&self, other: &PatternDef) -> bool {
        let other = other.for_drawing(self.metric);
        if self.lines.len() != other.lines.len() || self.lines.is_empty() {
            return false;
        }
        let size = self
            .lines
            .iter()
            .flat_map(|l| [l.origin.0, l.origin.1, l.delta.0, l.delta.1])
            .chain(self.lines.iter().flat_map(|l| l.dashes.iter().copied()))
            .fold(1.0_f64, |m, x| m.max(x.abs()));
        let tol = 1e-6 * size;
        let near = |x: f64, y: f64| (x - y).abs() <= tol;
        let shift = (
            self.lines[0].origin.0 - other.lines[0].origin.0,
            self.lines[0].origin.1 - other.lines[0].origin.1,
        );
        self.lines.iter().zip(&other.lines).all(|(a, b)| {
            let turn = (a.angle - b.angle).rem_euclid(360.0);
            (turn < 1e-6 || turn > 360.0 - 1e-6)
                && near(a.delta.0, b.delta.0)
                && near(a.delta.1, b.delta.1)
                && near(a.origin.0 - shift.0, b.origin.0)
                && near(a.origin.1 - shift.1, b.origin.1)
                && a.dashes.len() == b.dashes.len()
                && a.dashes.iter().zip(&b.dashes).all(|(x, y)| near(*x, *y))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::catalog::builtin;
    use super::*;
    use crate::Point;

    fn drawn(name: &str, scale: f64, degrees: f64, origin: Point) -> HatchPattern {
        let def = builtin().find(name).expect("built in");
        HatchPattern::from_definition(
            def,
            PatternType::Predefined,
            scale,
            degrees.to_radians(),
            origin,
        )
        .expect("pattern")
    }

    #[test]
    fn a_hatch_gives_back_the_definition_it_was_drawn_from() {
        for name in ["ANSI31", "ANSI37", "BRICK", "AR-HBONE", "ESCHER"] {
            let Some(def) = builtin().find(name) else {
                continue;
            };
            let hatch = drawn(name, 2.5, 30.0, Point::new(12.0, -7.0));
            let back = hatch.definition(def.metric).expect("named");
            assert_eq!(back.name, def.name);
            assert!(back.same_lines(def), "{name}: {back:?}");
            assert!(def.same_lines(&back), "{name} both ways");
        }
    }

    #[test]
    fn the_scale_and_angle_are_taken_out_so_two_sizes_give_one_pattern() {
        let small = drawn("ANSI31", 1.0, 0.0, Point::default());
        let large = drawn("ANSI31", 4.0, 45.0, Point::new(3.0, 3.0));
        let (a, b) = (
            small.definition(false).expect("a"),
            large.definition(false).expect("b"),
        );
        assert!(a.same_lines(&b));
        // The numbers read as in the .pat file, without rounding noise.
        assert_eq!(a.to_pat().lines().nth(1), b.to_pat().lines().nth(1));
    }

    #[test]
    fn other_lines_are_another_pattern() {
        let ansi31 = drawn("ANSI31", 1.0, 0.0, Point::default());
        let ansi32 = drawn("ANSI32", 1.0, 0.0, Point::default());
        let a = ansi31.definition(false).expect("a");
        let b = ansi32.definition(false).expect("b");
        assert!(!a.same_lines(&b));
        let mut wider = a.clone();
        wider.lines[0].delta.1 *= 1.5;
        assert!(!a.same_lines(&wider));
    }

    #[test]
    fn the_unit_is_taken_into_account() {
        let inches = builtin().find("ANSI31").expect("built in").clone();
        let millimetres = inches.for_drawing(true);
        assert!(millimetres.same_lines(&inches));
        let mut wrong = inches.clone();
        wrong.metric = true;
        assert!(!wrong.same_lines(&inches));
    }

    #[test]
    fn a_user_defined_pattern_has_no_definition() {
        let user = HatchPattern::user_defined(2.0, 0.0, true, Point::default()).expect("user");
        assert!(user.definition(true).is_none());
    }
}
