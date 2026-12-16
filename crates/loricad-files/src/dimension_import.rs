//! A dimension from the values a DXF or DWG file keeps of it: the definition
//! points (named after their DXF groups), the angles and the text. The picture
//! the file also keeps in an anonymous block is not used; ours is drawn from
//! the points.

use std::f64::consts::{FRAC_PI_2, TAU};

use loricad_core::dimension::lines_angle_points;
use loricad_core::{Ccs, DimKind, DimStyle, DimText, Dimension, Point};

/// What a file says of a dimension. Angles are radians.
#[derive(Clone, Debug, Default)]
pub(crate) struct Parts {
    /// DXF's type: 0 rotated, 1 aligned, 2 angle between lines, 3 diameter,
    /// 4 radius, 5 angle from three points, 6 ordinate.
    pub kind: i64,
    /// A radius that is a large one, drawn with a jog.
    pub large: bool,
    /// An ordinate along X.
    pub x_datum: bool,
    pub p10: Option<Point>,
    pub p13: Option<Point>,
    pub p14: Option<Point>,
    pub p15: Option<Point>,
    pub p16: Option<Point>,
    /// Group 50.
    pub rotation: f64,
    /// Group 52, from the dimension line.
    pub oblique: Option<f64>,
    /// Group 51.
    pub horizontal: f64,
    /// Group 40.
    pub leader_length: Option<f64>,
    /// Group 1, empty for the measurement.
    pub text: String,
    /// Where the user put the text: the point of the line it stands over.
    pub text_position: Option<Point>,
    /// Group 53.
    pub text_angle: Option<f64>,
}

impl Parts {
    /// The dimension in `style`, or `None` for a type not known or one with
    /// a point missing.
    pub(crate) fn build(self, style: &DimStyle) -> Option<Dimension> {
        let mut dimension = match self.kind {
            0 | 1 => {
                let (p1, p2, line_point) = (self.p13?, self.p14?, self.p10?);
                let aligned = self.kind == 1;
                let line = if aligned {
                    (p2.y - p1.y).atan2(p2.x - p1.x)
                } else {
                    self.rotation
                };
                let mut d = if aligned {
                    Dimension::aligned(p1, p2, line_point, style)
                } else {
                    Dimension::linear(p1, p2, line_point, line, style)
                };
                if let (Some(slant), DimKind::Linear { oblique, .. }) = (self.oblique, &mut d.kind)
                {
                    if (slant - FRAC_PI_2).abs() > 1e-9 {
                        *oblique = Some((line + slant).rem_euclid(TAU));
                    }
                }
                d
            }
            2 => {
                let first = (self.p13?, self.p14?);
                let second = (self.p15?, self.p10?);
                let (vertex, p1, p2) = lines_angle_points(first, second)?;
                Dimension::angular(vertex, p1, p2, self.p16?, true, style)
            }
            5 => Dimension::angular(self.p15?, self.p13?, self.p14?, self.p10?, false, style),
            3 => {
                let (far, chord) = (self.p10?, self.p15?);
                let centre = Point::new((far.x + chord.x) / 2.0, (far.y + chord.y) / 2.0);
                Dimension::diameter(centre, chord, style)
            }
            4 if self.large => Dimension::jogged(self.p10?, self.p13?, self.p14?, self.p15?, style),
            4 => Dimension::radius(self.p10?, self.p15?, style),
            6 => {
                // Measured from the UCS origin (10), its X axis turned by
                // the negative of the horizontal direction (51).
                let frame = Ccs::new(self.p10.unwrap_or_default(), -self.horizontal);
                Dimension::ordinate_in(frame, self.p13?, self.p14?, self.x_datum, style)
            }
            _ => return None,
        };
        if let DimKind::Radial {
            leader_length,
            jog: None,
            ..
        } = &mut dimension.kind
        {
            if let Some(length) = self.leader_length.filter(|l| *l >= 0.0) {
                *leader_length = length;
            }
        }
        dimension.text = DimText::from_entry(&self.text);
        dimension.text_angle = self.text_angle;
        Some(match self.text_position {
            Some(at) => dimension.with_text_anchor(at),
            None => dimension,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Option<Point> {
        Some(Point::new(x, y))
    }

    fn measured(parts: Parts) -> f64 {
        let made = parts.build(&DimStyle::default()).unwrap();
        made.measurement().unwrap()
    }

    #[test]
    fn every_type_measures_what_its_points_say() {
        let points = Parts {
            p10: at(40.0, 20.0),
            p13: at(0.0, 0.0),
            p14: at(40.0, 30.0),
            ..Parts::default()
        };
        assert_eq!(measured(points.clone()), 40.0);
        assert_eq!(
            measured(Parts {
                kind: 1,
                ..points.clone()
            }),
            50.0
        );
        // From the origin (10) to the feature (13), along Y then along X.
        let ordinate = Parts { kind: 6, ..points };
        assert_eq!(measured(ordinate.clone()), -20.0);
        assert_eq!(
            measured(Parts {
                x_datum: true,
                ..ordinate
            }),
            -40.0
        );
        let round = Parts {
            kind: 4,
            p10: at(0.0, 0.0),
            p15: at(30.0, 40.0),
            ..Parts::default()
        };
        assert_eq!(measured(round.clone()), 50.0);
        assert_eq!(measured(Parts { kind: 3, ..round }), 50.0);
        let corner = Parts {
            kind: 5,
            p10: at(5.0, 5.0),
            p13: at(10.0, 0.0),
            p14: at(0.0, 10.0),
            p15: at(0.0, 0.0),
            ..Parts::default()
        };
        assert!((measured(corner) - FRAC_PI_2).abs() < 1e-12);
        let lines = Parts {
            kind: 2,
            p13: at(0.0, 0.0),
            p14: at(10.0, 0.0),
            p15: at(0.0, 0.0),
            p10: at(0.0, 10.0),
            p16: at(5.0, 5.0),
            ..Parts::default()
        };
        assert!((measured(lines) - FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn a_missing_point_or_an_unknown_type_makes_none() {
        let style = DimStyle::default();
        assert!(Parts::default().build(&style).is_none());
        assert!(Parts {
            kind: 9,
            ..Parts::default()
        }
        .build(&style)
        .is_none());
    }
}
