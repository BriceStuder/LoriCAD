//! Dimensions from a DWG, through the conversion the DXF reader uses
//! (`dimension_import`).

use loricad_core::{Dimension, Point};
use loricad_dwg::DwgDimension;

use super::dimstyle::DimStyles;
use super::text::Styles;
use crate::dimension_import::Parts;

/// The dimension in its style, with what it changes there, or `None` when its
/// points measure nothing.
pub(super) fn dimension(
    d: &DwgDimension,
    styles: &DimStyles,
    text_styles: &Styles,
) -> Option<Dimension> {
    let point = |p: [f64; 2]| Point::new(p[0], p[1]);
    Parts {
        kind: d.kind as i64,
        x_datum: d.x_datum,
        p10: Some(point(d.p10)),
        p13: d.p13.map(point),
        p14: d.p14.map(point),
        p15: d.p15.map(point),
        p16: d.p16.map(point),
        rotation: d.rotation,
        oblique: d.oblique,
        horizontal: d.horizontal,
        leader_length: d.leader_length,
        arc_leader: d.arc_leader,
        measurement: d.measurement,
        text: d.text.clone(),
        text_position: d.text_position.map(point),
        text_angle: d.text_angle,
    }
    .build(&styles.changed(d.style, &d.overrides, text_styles))
    .filter(|made| made.measurement().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dwg::dimstyle::import_styles;
    use loricad_core::{DimText, Document};
    use loricad_dwg::{DimValue, DwgDimOverrides, DwgDimStyle, DwgDimensionKind, DwgHandle};

    fn linear(style: u64) -> DwgDimension {
        DwgDimension {
            kind: DwgDimensionKind::Linear,
            p10: [40.0, 10.0],
            p13: Some([0.0, 0.0]),
            p14: Some([40.0, 0.0]),
            p15: None,
            p16: None,
            rotation: 0.0,
            oblique: None,
            horizontal: 0.0,
            leader_length: None,
            x_datum: false,
            arc_leader: false,
            measurement: None,
            text: String::new(),
            text_position: None,
            text_angle: None,
            style: Some(DwgHandle(style)),
            overrides: DwgDimOverrides::default(),
        }
    }

    fn record(handle: u64, name: &str, height: f64) -> DwgDimStyle {
        DwgDimStyle {
            handle: DwgHandle(handle),
            name: name.to_owned(),
            vars: vec![(140, DimValue::Real(height))],
            text_style: None,
            arrows: [None, None, None],
        }
    }

    #[test]
    fn a_dimension_takes_the_style_its_handle_names() {
        let mut document = Document::default();
        let records = [
            record(0x20, "Plans", 3.5),
            record(0x21, "Standard", 2.0),
            record(0x22, "PLANS", 9.0),
        ];
        let styles = import_styles(&mut document, &records, &Styles::default());
        let made = |handle| dimension(&linear(handle), &styles, &Styles::default()).unwrap();
        assert_eq!(Some(&made(0x20).style), document.dim_style_named("Plans"));
        // A repeated name is the style before it; a missing one, Standard.
        assert_eq!(made(0x22).style.text_height, 3.5);
        assert_eq!(&made(0x99).style, document.dim_style());
        assert_eq!(made(0x99).style.text_height, 2.0);
    }

    #[test]
    fn typed_and_moved_text_is_kept_and_a_dimension_of_nothing_refused() {
        let styles = DimStyles::default();
        let mut d = linear(0);
        d.text = "1200 environ".to_owned();
        d.text_position = Some([55.0, 12.0]);
        let made = dimension(&d, &styles, &Styles::default()).unwrap();
        assert_eq!(made.measurement(), Some(40.0));
        assert_eq!(made.text, DimText::Custom("1200 environ".to_owned()));
        // The file's point is on the line, and the text stands over it.
        let on_line = made.text_anchor().unwrap();
        assert!((on_line.x - 55.0).abs() < 1e-9 && (on_line.y - 12.0).abs() < 1e-9);
        assert!(made.text_centre().unwrap().y > 13.0);
        d.kind = DwgDimensionKind::Radius;
        d.p15 = Some(d.p10);
        assert!(dimension(&d, &styles, &Styles::default()).is_none());
    }
}
