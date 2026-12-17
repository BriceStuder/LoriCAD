//! DIMENSION entities of the seven fixed types (Open Design Specification
//! §20.4.22 to §20.4.28), and the arc length and jogged radius dimensions,
//! which are classes of the file: the definition points, the style, the text
//! and where the user put it. The picture AutoCAD keeps in an anonymous block
//! (`*D`) is not followed: a dimension is drawn from its points.
//!
//! The field order was checked against two other readers, LibreDWG's
//! `dwg.spec` and acadrust's `read_common_dimension_data`, which agree.

use std::f64::consts::PI;

use crate::common::{CommonData, CommonHandles};
use crate::dim_override::{self, DwgDimOverrides, StoredOverrides};
use crate::entities::Point3;
use crate::error::DwgError;
use crate::geometry::{elevation_matters, Orientation};
use crate::handles::DwgHandle;
use crate::limits::DwgLimits;
use crate::object::ObjectStreams;
use crate::pass::{Pass, Record, Stored};
use crate::report::{Degradation, ImportReport, Skipped};
use crate::shapes::{all_sane, orientation, Shape};
use crate::tables::next_handle;
use crate::types::{FixedType, ObjectKind};
use crate::version::DwgVersion;

/// What a dimension measures. The discriminants are DXF's type (group 70),
/// but for an arc length: files give it 5 too, under its own entity name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DwgDimensionKind {
    /// Horizontal, vertical or at a rotation.
    Linear = 0,
    Aligned = 1,
    /// The angle between two lines.
    AngularLines = 2,
    Diameter = 3,
    Radius = 4,
    /// The angle at a vertex between two points.
    AngularPoints = 5,
    Ordinate = 6,
    /// `ARC_DIMENSION`: the length of an arc about `p15` between `p13` and
    /// `p14`, the dimension arc through `p10`.
    ArcLength = 8,
    /// `LARGE_RADIAL_DIMENSION`: a radius from `p10` to `p15`, its line drawn
    /// to a centre shown at `p13`, with a jog at `p14`.
    JoggedRadius = 9,
}

/// A dimension in the drawing plane. The points are named after their DXF
/// groups, and what each one is depends on the kind as it does there; one the
/// kind does not have is `None`. Angles are radians, and `None` at zero, which
/// stands for "not given" in both formats.
#[derive(Clone, Debug, PartialEq)]
pub struct DwgDimension {
    pub kind: DwgDimensionKind,
    /// Group 10: on the dimension line, the far side of a diameter, the
    /// centre of a radius, the origin of an ordinate, the end of the second
    /// line of an angle.
    pub p10: [f64; 2],
    pub p13: Option<[f64; 2]>,
    pub p14: Option<[f64; 2]>,
    pub p15: Option<[f64; 2]>,
    pub p16: Option<[f64; 2]>,
    /// The direction of a linear dimension's line.
    pub rotation: f64,
    /// The slant of the extension lines from the dimension line.
    pub oblique: Option<f64>,
    /// The horizontal direction (group 51): less the turn of the coordinate
    /// system the dimension was made in. For an ordinate, the turn that gives
    /// the axis it measures along its direction.
    pub horizontal: f64,
    /// The leader of a radius or diameter.
    pub leader_length: Option<f64>,
    /// An ordinate measured along X rather than Y.
    pub x_datum: bool,
    /// An arc length with a leader from its text to the arc.
    pub arc_leader: bool,
    /// What AutoCAD measured, which R14 does not store. It tells which of the
    /// two arcs between its ends an arc length is of.
    pub measurement: Option<f64>,
    /// The text as typed; empty for the measurement.
    pub text: String,
    /// The middle of a text the user moved.
    pub text_position: Option<[f64; 2]>,
    pub text_angle: Option<f64>,
    /// One of the drawing's dimension styles.
    pub style: Option<DwgHandle>,
    /// What this dimension changes in it.
    pub overrides: DwgDimOverrides,
}

/// A dimension as stored.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DimensionData {
    pub extrusion: Point3,
    pub elevation: f64,
    /// In the plane of the extrusion, as is the arc point (`p16`) of an angle
    /// between two lines; the other points are world coordinates.
    pub text_middle: [f64; 2],
    /// The text is where the style puts it.
    pub text_at_home: bool,
    pub p10: Point3,
    pub p13: Option<Point3>,
    pub p14: Option<Point3>,
    pub p15: Option<Point3>,
    pub overrides: Vec<StoredOverrides>,
    /// The kind, the angles, the text and the style. Its points and what it
    /// changes in the style are not set.
    pub flat: DwgDimension,
}

/// The kind an object type stands for, or `None` for another object.
fn kind_of(kind: &ObjectKind) -> Option<DwgDimensionKind> {
    let fixed = match kind {
        ObjectKind::Fixed(fixed) => *fixed,
        ObjectKind::Class { dxf_name, .. } => {
            return match dxf_name.as_str() {
                "ARC_DIMENSION" => Some(DwgDimensionKind::ArcLength),
                "LARGE_RADIAL_DIMENSION" => Some(DwgDimensionKind::JoggedRadius),
                _ => None,
            }
        }
        ObjectKind::Unknown(_) => return None,
    };
    Some(match fixed {
        FixedType::DimensionOrdinate => DwgDimensionKind::Ordinate,
        FixedType::DimensionLinear => DwgDimensionKind::Linear,
        FixedType::DimensionAligned => DwgDimensionKind::Aligned,
        FixedType::DimensionAngular3Pt => DwgDimensionKind::AngularPoints,
        FixedType::DimensionAngular2Ln => DwgDimensionKind::AngularLines,
        FixedType::DimensionRadius => DwgDimensionKind::Radius,
        FixedType::DimensionDiameter => DwgDimensionKind::Diameter,
        _ => return None,
    })
}

fn given(angle: f64) -> Option<f64> {
    (angle != 0.0).then_some(angle)
}

/// DIMENSION: the fields every kind has, its own points, then the style and
/// the picture's block (not read) among the handles.
pub(crate) fn read_dimension(
    s: &mut ObjectStreams<'_>,
    kind: DwgDimensionKind,
    base: DwgHandle,
    limits: &DwgLimits,
) -> Result<DimensionData, DwgError> {
    let version = s.version();
    if version >= DwgVersion::R2010 {
        s.data.rc()?; // class version
    }
    let extrusion = s.data.bd3()?;
    let text_middle = s.data.rd2()?;
    let elevation = s.data.bd()?;
    let flags = s.data.rc()?;
    let text = s.text(limits.max_string_code_units)?;
    let d = &mut s.data;
    let text_angle = given(d.bd()?);
    let horizontal = d.bd()?;
    d.bd3()?; // the scale of the picture's block
    d.bd()?; // and its rotation
    let mut measurement = None;
    if version >= DwgVersion::R2000 {
        d.bs()?; // attachment point
        d.bs()?; // line spacing style
        d.bd()?; // line spacing factor
        measurement = Some(d.bd()?);
    }
    if version.has_string_stream() {
        d.bit()?; // unknown
        d.bit()?; // first arrowhead flipped
        d.bit()?; // second arrowhead flipped
    }
    d.rd2()?; // where the picture's block is placed

    let mut out = DimensionData {
        extrusion,
        elevation,
        text_middle,
        text_at_home: flags & 1 != 0,
        p10: [0.0; 3],
        p13: None,
        p14: None,
        p15: None,
        overrides: Vec::new(),
        flat: DwgDimension {
            kind,
            p10: [0.0; 2],
            p13: None,
            p14: None,
            p15: None,
            p16: None,
            rotation: 0.0,
            oblique: None,
            horizontal,
            leader_length: None,
            x_datum: false,
            arc_leader: false,
            measurement,
            text,
            text_position: None,
            text_angle,
            style: None,
            overrides: DwgDimOverrides::default(),
        },
    };
    match kind {
        DwgDimensionKind::Linear | DwgDimensionKind::Aligned => {
            out.p13 = Some(d.bd3()?);
            out.p14 = Some(d.bd3()?);
            out.p10 = d.bd3()?;
            out.flat.oblique = given(d.bd()?);
            if kind == DwgDimensionKind::Linear {
                out.flat.rotation = d.bd()?;
            }
        }
        DwgDimensionKind::AngularLines => {
            out.flat.p16 = Some(d.rd2()?);
            out.p13 = Some(d.bd3()?);
            out.p14 = Some(d.bd3()?);
            out.p15 = Some(d.bd3()?);
            out.p10 = d.bd3()?;
        }
        DwgDimensionKind::AngularPoints => {
            out.p10 = d.bd3()?;
            out.p13 = Some(d.bd3()?);
            out.p14 = Some(d.bd3()?);
            out.p15 = Some(d.bd3()?);
        }
        DwgDimensionKind::Radius => {
            out.p10 = d.bd3()?;
            out.p15 = Some(d.bd3()?);
            out.flat.leader_length = Some(d.bd()?);
        }
        DwgDimensionKind::Diameter => {
            out.p15 = Some(d.bd3()?);
            out.p10 = d.bd3()?;
            out.flat.leader_length = Some(d.bd()?);
        }
        DwgDimensionKind::Ordinate => {
            out.p10 = d.bd3()?;
            out.p13 = Some(d.bd3()?);
            out.p14 = Some(d.bd3()?);
            out.flat.x_datum = d.rc()? & 1 != 0;
        }
        DwgDimensionKind::ArcLength => {
            out.p10 = d.bd3()?;
            out.p13 = Some(d.bd3()?);
            out.p14 = Some(d.bd3()?);
            out.p15 = Some(d.bd3()?);
            d.bit()?; // of a part of the arc, which the points give
            d.bd()?; // the angles of the ends, which mirroring
            d.bd()?; // leaves as they were
            out.flat.arc_leader = d.bit()?;
            d.bd3()?; // the ends of the leader, which AutoCAD
            d.bd3()?; // works out again
        }
        DwgDimensionKind::JoggedRadius => {
            out.p10 = d.bd3()?;
            out.p15 = Some(d.bd3()?);
            d.bd()?; // leader length, always 0
            out.p13 = Some(d.bd3()?);
            out.p14 = Some(d.bd3()?);
        }
    }
    out.flat.style = next_handle(s, base, limits)?;
    Ok(out)
}

/// Reads a dimension into the pass. `false` when `kind` is another type. One
/// that does not read is left out and counted, not a damaged file.
pub(crate) fn store(
    s: &mut ObjectStreams<'_>,
    handle: DwgHandle,
    kind: &ObjectKind,
    (common, refs): (&CommonData, &CommonHandles),
    limits: &DwgLimits,
    pass: &mut Pass,
) -> bool {
    let Some(kind) = kind_of(kind) else {
        return false;
    };
    let look = crate::mesh::look_of(common, refs);
    match read_dimension(s, kind, handle, limits) {
        Ok(mut data) => {
            data.overrides = dim_override::read(s, common, limits);
            let stored = Stored::Dimension(Box::new(data));
            pass.records.insert(handle, Record { look, stored });
        }
        Err(_) => {
            pass.others.insert(handle, "DIMENSION (unreadable)".into());
        }
    }
    true
}

fn plan(p: Point3) -> [f64; 2] {
    [p[0], p[1]]
}

/// The dimension seen from above. Under a downward extrusion what is stored
/// in its own plane is mirrored in X (see [`mirror_angles`]).
pub(crate) fn dimension(
    d: &DimensionData,
    pass: &Pass,
    report: &mut ImportReport,
) -> Result<Shape, Skipped> {
    let points = [Some(d.p10), d.p13, d.p14, d.p15];
    let coords: Vec<f64> = points.iter().flatten().flatten().copied().collect();
    let mut flat = d.flat.clone();
    let arc = flat.p16.unwrap_or_default();
    let angles = [
        flat.rotation,
        flat.horizontal,
        flat.oblique.unwrap_or(0.0),
        flat.text_angle.unwrap_or(0.0),
    ];
    if ![&coords[..], &d.text_middle, &arc, &angles, &[d.elevation]]
        .iter()
        .all(|values| all_sane(values))
    {
        return Err(Skipped::InvalidGeometry);
    }
    let o = orientation(d.extrusion)?;
    let scale = coords.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if points
        .iter()
        .flatten()
        .any(|p| elevation_matters(p[2], scale))
    {
        report.degrade(Degradation::ElevationFlattened);
    }
    flat.p10 = plan(d.p10);
    flat.p13 = d.p13.map(plan);
    flat.p14 = d.p14.map(plan);
    flat.p15 = d.p15.map(plan);
    flat.p16 = flat.p16.map(|p| o.point(p));
    flat.text_position = (!d.text_at_home).then(|| o.point(d.text_middle));
    if o == Orientation::Mirrored {
        mirror_angles(&mut flat);
    }
    flat.overrides = dim_override::resolve(&d.overrides, pass, report);
    Ok(Shape::Dimension(Box::new(flat)))
}

/// Turns the angles of a dimension stored in a plane seen from below. The
/// mirror in X takes a direction `a` to `PI - a`; for a line, which has no
/// direction, that is also `-a`.
fn mirror_angles(d: &mut DwgDimension) {
    // Lines: the dimension line, and the extension lines from it.
    d.rotation = -d.rotation;
    d.oblique = d.oblique.map(|a| PI - a);
    // The way the text reads.
    d.text_angle = d.text_angle.map(|a| PI - a);
    // The frame's X axis is at `-horizontal`. Seen from below, its Y axis is a
    // quarter turn clockwise from X, where the reader of an ordinate takes it
    // counter-clockwise: the axis measured is the one that has to be right.
    d.horizontal = if d.kind == DwgDimensionKind::Ordinate && !d.x_datum {
        -d.horizontal
    } else {
        PI - d.horizontal
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{BitWriter, Buffers};

    const BASE: DwgHandle = DwgHandle(0x90);
    const UP: Point3 = [0.0, 0.0, 1.0];
    const DOWN: Point3 = [0.0, 0.0, -1.0];

    /// The fields every kind has, as `version` stores them, without the text
    /// when the version keeps it in its own stream.
    fn common(version: DwgVersion, extrusion: Point3, flags: u8, text: &str) -> BitWriter {
        let mut d = BitWriter::new();
        if version >= DwgVersion::R2010 {
            d.rc(0);
        }
        d.bd3(extrusion).rd2([5.0, 12.0]).bd(0.0).rc(flags);
        if !version.has_string_stream() {
            d.code_page_text(text.as_bytes());
        }
        d.bd(0.5).bd(0.25); // text angle, horizontal direction
        d.bd3([1.0; 3]).bd(0.0);
        if version >= DwgVersion::R2000 {
            d.bs(5).bs(1).bd(1.0).bd(40.0);
        }
        if version.has_string_stream() {
            d.bit(false).bit(false).bit(false);
        }
        d.rd2([0.0, 0.0]);
        d
    }

    fn handles() -> BitWriter {
        let mut h = BitWriter::new();
        h.handle(5, 0x21).handle(5, 0x77); // the style, the picture's block
        h
    }

    fn read(data: &BitWriter, version: DwgVersion, kind: DwgDimensionKind) -> DimensionData {
        let mut strings = BitWriter::new();
        strings.text("<> env.");
        let b = Buffers::new(data, &strings, &handles());
        let mut s = if version.has_string_stream() {
            b.streams()
        } else {
            b.streams_of(version)
        };
        read_dimension(&mut s, kind, BASE, &DwgLimits::default()).unwrap()
    }

    fn flat(d: &DimensionData) -> DwgDimension {
        let mut report = ImportReport::new(DwgVersion::R2010);
        match dimension(d, &Pass::default(), &mut report) {
            Ok(Shape::Dimension(d)) => {
                assert!(report.degraded.is_empty());
                *d
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_linear_dimension_reads_the_same_in_every_layout() {
        for version in [
            DwgVersion::R14,
            DwgVersion::R2000,
            DwgVersion::R2004,
            DwgVersion::R2010,
        ] {
            let mut d = common(version, UP, 2, "<> env.");
            d.bd3([1.0, 2.0, 0.0])
                .bd3([41.0, 2.0, 0.0])
                .bd3([41.0, 10.0, 0.0])
                .bd(0.0)
                .bd(0.75);
            let made = flat(&read(&d, version, DwgDimensionKind::Linear));
            assert_eq!(
                (made.p13, made.p14, made.p10),
                (Some([1.0, 2.0]), Some([41.0, 2.0]), [41.0, 10.0]),
                "{version:?}"
            );
            assert_eq!((made.rotation, made.oblique), (0.75, None));
            assert_eq!(made.text, "<> env.");
            // Bit 1 of the flags is clear: the user moved the text.
            assert_eq!(made.text_position, Some([5.0, 12.0]));
            assert_eq!((made.text_angle, made.horizontal), (Some(0.5), 0.25));
            assert_eq!(made.style, Some(DwgHandle(0x21)));
        }
    }

    #[test]
    fn each_kind_has_its_own_points_in_its_own_order() {
        let v = DwgVersion::R2010;
        let (a, b, c, e) = (
            [1.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
        );
        let plan = |p: Point3| Some([p[0], p[1]]);

        let mut d = common(v, UP, 3, "");
        d.bd3(a).bd3(b).bd3(c).bd(1.2);
        let made = flat(&read(&d, v, DwgDimensionKind::Aligned));
        assert_eq!(
            (made.p13, made.p14, Some(made.p10)),
            (plan(a), plan(b), plan(c))
        );
        assert_eq!((made.oblique, made.text_position), (Some(1.2), None));

        let mut d = common(v, UP, 3, "");
        d.rd2([9.0, 8.0]).bd3(a).bd3(b).bd3(c).bd3(e);
        let made = flat(&read(&d, v, DwgDimensionKind::AngularLines));
        assert_eq!(made.p16, Some([9.0, 8.0]));
        assert_eq!((made.p13, made.p14), (plan(a), plan(b)));
        assert_eq!((made.p15, Some(made.p10)), (plan(c), plan(e)));

        let mut d = common(v, UP, 3, "");
        d.bd3(a).bd3(b).bd3(c).bd3(e);
        let made = flat(&read(&d, v, DwgDimensionKind::AngularPoints));
        assert_eq!((Some(made.p10), made.p13), (plan(a), plan(b)));
        assert_eq!((made.p14, made.p15), (plan(c), plan(e)));

        // A radius stores group 10 first, a diameter group 15.
        let mut d = common(v, UP, 3, "");
        d.bd3(a).bd3(b).bd(7.0);
        let made = flat(&read(&d, v, DwgDimensionKind::Radius));
        assert_eq!((Some(made.p10), made.p15), (plan(a), plan(b)));
        assert_eq!(made.leader_length, Some(7.0));
        let made = flat(&read(&d, v, DwgDimensionKind::Diameter));
        assert_eq!((Some(made.p10), made.p15), (plan(b), plan(a)));

        let mut d = common(v, UP, 3, "");
        d.bd3(a).bd3(b).bd3(c).rc(1);
        let made = flat(&read(&d, v, DwgDimensionKind::Ordinate));
        assert_eq!((Some(made.p10), made.p13), (plan(a), plan(b)));
        assert_eq!((made.p14, made.x_datum), (plan(c), true));

        let mut d = common(v, UP, 3, "");
        d.bd3(a).bd3(b).bd3(c).bd3(e);
        d.bit(false).bd(0.5).bd(1.5).bit(true).bd3(b).bd3(c);
        let made = flat(&read(&d, v, DwgDimensionKind::ArcLength));
        assert_eq!((Some(made.p10), made.p13), (plan(a), plan(b)));
        assert_eq!((made.p14, made.p15), (plan(c), plan(e)));
        assert_eq!((made.arc_leader, made.measurement), (true, Some(40.0)));
        assert_eq!(made.style, Some(DwgHandle(0x21)));

        let mut d = common(v, UP, 3, "");
        d.bd3(a).bd3(b).bd(0.0).bd3(c).bd3(e);
        let made = flat(&read(&d, v, DwgDimensionKind::JoggedRadius));
        assert_eq!((Some(made.p10), made.p15), (plan(a), plan(b)));
        assert_eq!((made.p13, made.p14), (plan(c), plan(e)));
    }

    #[test]
    fn a_downward_extrusion_mirrors_what_is_stored_in_its_plane() {
        let v = DwgVersion::R2010;
        let mut d = common(v, DOWN, 2, "");
        d.rd2([9.0, 8.0])
            .bd3([1.0, 0.0, 0.0])
            .bd3([2.0, 0.0, 0.0])
            .bd3([3.0, 0.0, 0.0])
            .bd3([4.0, 0.0, 0.0]);
        let made = flat(&read(&d, v, DwgDimensionKind::AngularLines));
        assert_eq!(made.p13, Some([1.0, 0.0]), "a world point stays");
        assert_eq!(made.p16, Some([-9.0, 8.0]));
        assert_eq!(made.text_position, Some([-5.0, 12.0]));
        assert_eq!(made.text_angle, Some(PI - 0.5), "it reads the other way");
    }

    /// The coordinate an ordinate gives in its plane, of a feature 30 along
    /// the X axis of its frame and 7 along Y, is the one measured from above.
    #[test]
    fn a_downward_ordinate_measures_along_its_own_axes() {
        let v = DwgVersion::R2010;
        let horizontal: f64 = 0.25; // as `common` stores it
        let turn = -horizontal;
        let (x, y) = (30.0, 7.0);
        // In the plane of the extrusion, then in the world.
        let feature = [
            x * turn.cos() - y * turn.sin(),
            x * turn.sin() + y * turn.cos(),
        ];
        let feature = [-feature[0], feature[1], 0.0];
        for (x_datum, expected) in [(true, x), (false, y)] {
            let mut d = common(v, DOWN, 3, "");
            d.bd3([0.0; 3]).bd3(feature).bd3([50.0, 50.0, 0.0]);
            d.rc(u8::from(x_datum));
            let made = flat(&read(&d, v, DwgDimensionKind::Ordinate));
            assert_eq!(made.x_datum, x_datum);
            let axis = -made.horizontal + if x_datum { 0.0 } else { PI / 2.0 };
            let along = feature[0] * axis.cos() + feature[1] * axis.sin();
            assert!((along - expected).abs() < 1e-9, "{x_datum}: {along}");
        }
    }

    #[test]
    fn a_downward_slant_leans_the_other_way() {
        let v = DwgVersion::R2010;
        let mut d = common(v, DOWN, 3, "");
        d.bd3([0.0; 3]).bd3([-40.0, 0.0, 0.0]).bd3([0.0, 10.0, 0.0]);
        d.bd(1.2).bd(0.75);
        let made = flat(&read(&d, v, DwgDimensionKind::Linear));
        // The extension lines' direction in the plane, mirrored in X.
        let slant = made.rotation + made.oblique.unwrap();
        let wanted = PI - (0.75 + 1.2);
        assert!((slant - wanted).sin().abs() < 1e-9);
        assert!((made.rotation - (PI - 0.75)).sin().abs() < 1e-9);
    }

    #[test]
    fn a_raised_dimension_is_flattened_and_a_tilted_or_endless_one_skipped() {
        let v = DwgVersion::R2010;
        let mut d = common(v, UP, 3, "");
        d.bd3([1.0, 2.0, 30.0])
            .bd3([41.0, 2.0, 30.0])
            .bd3([41.0, 10.0, 30.0])
            .bd(0.0);
        let (mut data, pass) = (read(&d, v, DwgDimensionKind::Aligned), Pass::default());
        let mut report = ImportReport::new(v);
        assert!(dimension(&data, &pass, &mut report).is_ok());
        assert_eq!(
            report.degraded.get(&Degradation::ElevationFlattened),
            Some(&1)
        );
        data.extrusion = [0.0, 1.0, 0.0];
        assert_eq!(
            dimension(&data, &pass, &mut report),
            Err(Skipped::NonPlanar)
        );
        data.extrusion = UP;
        data.p10[0] = f64::NAN;
        assert_eq!(
            dimension(&data, &pass, &mut report),
            Err(Skipped::InvalidGeometry)
        );
    }
}
