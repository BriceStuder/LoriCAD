//! The DWG dimension style table, read as the DXF reader reads its own
//! (`dimstyle_import`), the text styles and the styles of the dimensions
//! found by handle.

use std::borrow::Cow;
use std::collections::HashMap;

use loricad_core::{DimStyle, Document};
use loricad_dwg::{DimValue, DwgDimOverrides, DwgDimStyle, DwgHandle};

use super::text::Styles;
use crate::dimstyle_import::{Changes, StyleRecord, StyleTable};
use crate::dxf::dimstyle_codec::Value;

fn value(v: &DimValue) -> Value {
    match v {
        DimValue::Real(r) => Value::Real(*r),
        DimValue::Int(i) => Value::Int(*i),
        DimValue::Text(t) => Value::Text(t.clone()),
    }
}

fn values(vars: &[(i32, DimValue)]) -> Vec<(i32, Value)> {
    vars.iter().map(|(code, v)| (*code, value(v))).collect()
}

/// The drawing's dimension styles by the handle of their record.
#[derive(Default)]
pub(super) struct DimStyles {
    table: StyleTable,
    by_handle: HashMap<DwgHandle, usize>,
}

impl DimStyles {
    /// The style of a dimension that names `handle` and changes `overrides`
    /// in it; `Standard` for a dimension whose style is not there.
    pub(super) fn changed(
        &self,
        handle: Option<DwgHandle>,
        overrides: &DwgDimOverrides,
        text_styles: &Styles,
    ) -> Cow<'_, DimStyle> {
        let named = handle.and_then(|h| self.by_handle.get(&h).copied());
        let changes = Changes {
            vars: values(&overrides.vars),
            text_style: overrides.text_style.map(|h| text_styles.id(Some(h))),
            arrows: overrides.arrows.clone(),
        };
        self.table
            .changed(named.or_else(|| self.table.find("Standard")), &changes)
    }
}

/// Put the file's dimension styles in the drawing, `Standard` first and
/// current. A record with no name, or with the name of one before it, is
/// left out; its dimensions are in `Standard`, or in the one before it.
pub(super) fn import_styles(
    document: &mut Document,
    records: &[DwgDimStyle],
    styles: &Styles,
) -> DimStyles {
    let mut out = DimStyles::default();
    for record in records {
        let at = out.table.push(StyleRecord {
            name: record.name.clone(),
            vars: values(&record.vars),
            text_style: Some(styles.id(record.text_style)),
            arrows: record.arrows.clone(),
        });
        if let Some(at) = at {
            out.by_handle.insert(record.handle, at);
        }
    }
    out.table.install(document);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::Arrow;

    fn record(name: &str, vars: Vec<(i32, DimValue)>, arrows: [Option<&str>; 3]) -> DwgDimStyle {
        DwgDimStyle {
            handle: DwgHandle(0x40),
            name: name.to_owned(),
            vars,
            text_style: None,
            arrows: arrows.map(|a| a.map(str::to_owned)),
        }
    }

    fn imported(records: &[DwgDimStyle]) -> Document {
        let mut document = Document::default();
        import_styles(&mut document, records, &Styles::default());
        document
    }

    #[test]
    fn the_variables_go_through_the_dxf_table() {
        let vars = vec![
            (140, DimValue::Real(3.5)),
            (41, DimValue::Real(2.0)),
            (271, DimValue::Int(1)),
            (3, DimValue::Text("<> mm".to_owned())),
            (147, DimValue::Real(-0.8)),
            (69, DimValue::Int(2)),
            (70, DimValue::Int(2)),
        ];
        let document = imported(&[record("Plans", vars, [None; 3])]);
        let style = document.dim_style_named("Plans").unwrap();
        assert_eq!(style.text_height, 3.5);
        assert_eq!(style.arrow_size, 2.0);
        assert_eq!(style.precision, 1);
        assert_eq!(style.post, "<> mm");
        assert!(style.text_frame && style.text_gap == 0.8);
        let yellow = loricad_core::Color::Rgb(255, 255, 0);
        assert_eq!(style.text_fill_color, Some(yellow));
        assert_eq!(style.arrow, Arrow::Closed);
    }

    #[test]
    fn standard_comes_first_and_is_current() {
        let document = imported(&[
            record("ISO-25", vec![], [None; 3]),
            record("Standard", vec![], [None; 3]),
        ]);
        let names: Vec<_> = document
            .dim_styles()
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names, ["Standard", "ISO-25"]);
        assert_eq!(document.dim_style().name, "Standard");
    }

    /// A dimension's style, of `records`, with `overrides` changed on it.
    fn changed(records: &[DwgDimStyle], overrides: DwgDimOverrides) -> DimStyle {
        let mut document = Document::default();
        let styles = import_styles(&mut document, records, &Styles::default());
        let at = records.first().map(|r| r.handle);
        let style = styles.changed(at, &overrides, &Styles::default());
        style.into_owned()
    }

    fn vars(vars: Vec<(i32, DimValue)>) -> DwgDimOverrides {
        DwgDimOverrides {
            vars,
            ..DwgDimOverrides::default()
        }
    }

    #[test]
    fn a_dimension_changes_only_what_it_overrides() {
        let own = vec![(140, DimValue::Real(2.5)), (41, DimValue::Real(3.0))];
        let plans = [record("Plans", own, [Some("_Open"), None, None])];
        let style = changed(&plans, vars(vec![(140, DimValue::Real(5.0))]));
        assert_eq!((style.name.as_str(), style.text_height), ("Plans", 5.0));
        assert_eq!((style.arrow_size, style.arrow), (3.0, Arrow::Open));
        let same = changed(&plans, DwgDimOverrides::default());
        assert_eq!(same.text_height, 2.5);
        // With no style to change, Standard's.
        let style = changed(&[], vars(vec![(271, DimValue::Int(0))]));
        assert_eq!((style.name.as_str(), style.precision), ("Standard", 0));
    }

    #[test]
    fn arrowheads_changed_on_one_dimension() {
        let name = |n: &str| Some(n.to_owned());
        let plans = [record("Plans", vec![], [Some("_Open"), None, None])];
        let two = DwgDimOverrides {
            vars: vec![(173, DimValue::Int(1))],
            text_style: None,
            arrows: [None, name("_Oblique"), name("")],
        };
        let style = changed(&plans, two);
        assert_eq!(
            (style.arrow, style.arrow2),
            (Arrow::Tick, Some(Arrow::Open)),
            "one with no block is the style's"
        );
        let closed = DwgDimOverrides {
            arrows: [name(""), None, None],
            ..DwgDimOverrides::default()
        };
        assert_eq!(changed(&plans, closed).arrow, Arrow::Closed);
    }
}
