//! The AutoCAD version a file is written for, which says what groups its
//! entities may have: AutoCAD refuses a whole drawing for one group that
//! came later.

use loricad_core::hatch::HatchFill;
use loricad_core::{Document, Entity};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Version {
    R2000,
    R2007,
    R2010,
}

impl Version {
    /// The oldest version that holds the drawing. Multileaders, tables,
    /// gradients and multiline attributes (AutoCAD 2008's, which kept the
    /// 2007 file) need AutoCAD 2007's file, and so do arc length and jogged
    /// radius dimensions, which came with AutoCAD 2006; a clip frame is a short (0/1/2)
    /// only from R2010, and so is an inverted image clip. (AutoCAD keeps a gradient beside a solid hatch in
    /// R2000, but shows only the solid hatch when it opens its own file.)
    pub(super) fn of(document: &Document) -> Self {
        if document.xrefs().iter().any(|xref| xref.clip.is_some())
            || super::image::any_inverted(document)
        {
            Self::R2010
        } else if super::mleader::has_any(document)
            || super::table::count(document) > 0
            || has_gradient(document)
            || super::dimension::own_entities(document) != (0, 0)
            || super::attribute_lines::any(document)
        {
            Self::R2007
        } else {
            Self::R2000
        }
    }

    /// What `$ACADVER` calls it.
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::R2000 => "AC1015",
            Self::R2007 => "AC1021",
            Self::R2010 => "AC1024",
        }
    }
}

/// Whether a hatch of the drawing or of one of its blocks has a gradient.
fn has_gradient(document: &Document) -> bool {
    let objects = document.objects().iter().map(|o| &o.entity);
    let children = document.blocks().iter().flat_map(|b| &b.entities);
    objects.chain(children.map(|child| &child.entity)).any(
        |entity| matches!(entity, Entity::Hatch(h) if matches!(h.fill, HatchFill::Gradient(_))),
    )
}

#[cfg(test)]
mod tests {
    use loricad_core::hatch::{
        HatchBoundary, HatchEdge, HatchEntity, HatchFill, HatchLoop, HatchLoopFlags, HatchSpline,
    };
    use loricad_core::mtext::{BackgroundFill, MTextBackground};
    use loricad_core::{Document, MText, Point, TextStyleId};

    use super::*;
    use crate::dxf::write::Out;

    const ALL: [Version; 3] = [Version::R2000, Version::R2007, Version::R2010];

    /// The group codes `write` puts out for each version.
    fn codes(write: impl Fn(&mut Out, Version)) -> [Vec<i32>; 3] {
        ALL.map(|version| {
            let mut out = Out::new();
            write(&mut out, version);
            let lines: Vec<&str> = out.text.split("\r\n").collect();
            let pairs = lines.as_chunks::<2>().0.iter();
            let codes = pairs.map(|[code, _]| code.trim().parse());
            codes.map(Result::unwrap).collect()
        })
    }

    #[test]
    fn a_hatch_has_the_groups_of_its_version() {
        let p = Point::new;
        let spline = HatchSpline {
            degree: 2,
            periodic: false,
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            control_points: vec![p(0.0, 0.0), p(2.0, 3.0), p(4.0, 0.0)],
            weights: Vec::new(),
            fit_points: Vec::new(),
            start_tangent: None,
            end_tangent: None,
        };
        let chord = HatchEdge::Line {
            start: p(4.0, 0.0),
            end: p(0.0, 0.0),
        };
        let outer = HatchLoop {
            flags: HatchLoopFlags(1),
            boundary: HatchBoundary::Edges(vec![HatchEdge::Spline(spline), chord]),
            sources: Vec::new(),
        };
        let hatch = HatchEntity::new(vec![outer], HatchFill::Solid);
        let found = codes(|out, version| super::super::hatch::hatch(out, version, &hatch).unwrap());
        // The fit points' count after the spline, then the sources' count.
        assert_eq!(
            found
                .each_ref()
                .map(|c| c.iter().filter(|c| **c == 97).count()),
            [1, 1, 2]
        );
    }

    #[test]
    fn a_text_background_is_where_its_version_has_it() {
        let mut text = MText::new(Point::new(0.0, 0.0), 2.5, "x", TextStyleId::STANDARD);
        text.background = Some(MTextBackground {
            fill: BackgroundFill::Window,
            scale: 1.5,
        });
        let document = Document::default();
        let found = codes(|out, version| {
            super::super::text::mtext(out, version, &document, &text).unwrap();
        });
        assert_eq!(
            found.each_ref().map(|c| c.contains(&1001)),
            [true, false, false]
        );
        for newer in &found[1..] {
            assert!(newer.ends_with(&[90, 63, 45, 441]), "{newer:?}");
        }
    }
}
