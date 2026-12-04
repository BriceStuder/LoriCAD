//! Turns DWG hatch records into the same entities used by DXF.

use loricad_core::hatch::{
    HatchBoundary, HatchEdge, HatchEntity, HatchError, HatchFill, HatchLoop, HatchLoopFlags,
    HatchPattern, HatchPolyline, HatchSpline, HatchStyle, PatternLine, PatternType,
};
use loricad_core::Point;
use loricad_dwg::{DwgHatch, DwgHatchBoundary, DwgHatchEdge};

fn point([x, y]: [f64; 2]) -> Point {
    Point::new(x, y)
}

fn points(values: &[[f64; 2]]) -> Vec<Point> {
    values.iter().copied().map(point).collect()
}

/// DWG stores clockwise edge angles in the opposite angular direction,
/// as DXF does. DWG angles are already in radians.
fn angle(value: f64, ccw: bool) -> f64 {
    if ccw {
        value
    } else {
        -value
    }
}

fn edge(e: &DwgHatchEdge) -> Result<HatchEdge, HatchError> {
    Ok(match e {
        DwgHatchEdge::Line { start, end } => HatchEdge::Line {
            start: point(*start),
            end: point(*end),
        },
        DwgHatchEdge::Arc {
            center,
            radius,
            start,
            end,
            ccw,
        } => HatchEdge::CircularArc {
            center: point(*center),
            radius: *radius,
            start_angle: angle(*start, *ccw),
            end_angle: angle(*end, *ccw),
            counter_clockwise: *ccw,
        },
        DwgHatchEdge::Ellipse {
            center,
            axis,
            ratio,
            start,
            end,
            ccw,
        } => HatchEdge::EllipticArc {
            center: point(*center),
            major_axis: point(*axis),
            minor_major_ratio: *ratio,
            start_param: angle(*start, *ccw),
            end_param: angle(*end, *ccw),
            counter_clockwise: *ccw,
        },
        DwgHatchEdge::Spline(s) => HatchEdge::Spline(HatchSpline {
            degree: u8::try_from(s.degree)
                .map_err(|_| HatchError::Unsupported("use this spline degree"))?,
            periodic: s.periodic,
            knots: s.knots.clone(),
            control_points: points(&s.controls),
            weights: s.weights.clone(),
            fit_points: points(&s.fits),
            start_tangent: s.tangents.map(|t| point(t[0])),
            end_tangent: s.tangents.map(|t| point(t[1])),
        }),
    })
}

pub(super) fn entity(h: &DwgHatch) -> Result<HatchEntity, HatchError> {
    let mut loops = Vec::with_capacity(h.loops.len());
    for l in &h.loops {
        let boundary = match &l.boundary {
            DwgHatchBoundary::Polyline {
                points: pts,
                bulges,
                closed,
            } => HatchBoundary::Polyline(HatchPolyline {
                vertices: points(pts),
                bulges: bulges.clone(),
                closed: *closed,
            }),
            DwgHatchBoundary::Edges(edges) => {
                HatchBoundary::Edges(edges.iter().map(edge).collect::<Result<_, _>>()?)
            }
        };
        loops.push(HatchLoop {
            flags: HatchLoopFlags(l.flags),
            boundary,
            sources: Vec::new(),
        });
    }

    let fill = match &h.pattern {
        None => HatchFill::Solid,
        Some(p) => {
            let kind = PatternType::from_code(i64::from(h.pattern_type))
                .ok_or(HatchError::Unsupported("use this pattern type"))?;
            let lines: Vec<_> = p
                .lines
                .iter()
                .map(|l| PatternLine {
                    angle: l.angle,
                    base: point(l.base),
                    offset: l.offset,
                    dashes: l.dashes.clone(),
                })
                .collect();
            HatchFill::Pattern(HatchPattern {
                pattern_type: kind,
                name: h.name.clone(),
                angle: p.angle,
                scale_or_spacing: p.scale,
                double: p.double,
                origin: crate::hatch_import::origin_of(&h.name, kind, p.scale, p.angle, &lines),
                lines,
            })
        }
    };
    let hatch = HatchEntity {
        elevation: h.elevation,
        loops,
        style: HatchStyle::from_code(i64::from(h.style))
            .ok_or(HatchError::Unsupported("use this hatch style"))?,
        fill,
        associative: false,
        seed_points: points(&h.seed_points),
        source_pixel_size: h.pixel_size,
    };
    hatch.validate()?;
    Ok(hatch)
}
