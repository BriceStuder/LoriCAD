//! The DWG dimension style table, put in the drawing through the same table
//! of variables the DXF reader uses (`dxf::dimstyle_codec`). What DXF reads
//! from names, DWG reads from handles: the arrowhead blocks and the text
//! style.

use std::borrow::Cow;
use std::collections::HashMap;

use loricad_core::{Arrow, DimStyle, Document};
use loricad_dwg::{DimValue, DwgDimOverrides, DwgDimStyle, DwgHandle};

use super::text::Styles;
use crate::dxf::dimstyle_codec::{apply, finish, install, Value};

/// `DIMSAH`: the two arrowheads are `DIMBLK1` and `DIMBLK2`, not `DIMBLK`.
const SEPARATE_ARROWS: i32 = 173;
/// `DIMTSZ`: above zero, ticks are drawn instead of arrowheads.
const TICK_SIZE: i32 = 142;

fn value(v: &DimValue) -> Value {
    match v {
        DimValue::Real(r) => Value::Real(*r),
        DimValue::Int(i) => Value::Int(*i),
        DimValue::Text(t) => Value::Text(t.clone()),
    }
}

/// The arrowhead an arrowhead block stands for. No block is the closed filled
/// one; an arrowhead not drawn here (dot, box, a user's block...) falls back
/// to it.
fn arrow(block: Option<&str>) -> Arrow {
    // Before R2000 the record stores the name without its underscore.
    let name = block.map(|b| b.trim_start_matches('_').to_ascii_uppercase());
    match name.as_deref() {
        Some("OPEN") => Arrow::Open,
        Some("NONE") => Arrow::None,
        Some("ARCHTICK" | "OBLIQUE") => Arrow::Tick,
        _ => Arrow::Closed,
    }
}

/// One record as a style.
fn style_of(record: &DwgDimStyle, styles: &Styles) -> DimStyle {
    let mut style = DimStyle {
        name: record.name.trim().to_owned(),
        text_style: styles.id(record.text_style),
        ..DimStyle::default()
    };
    let is_on = |code| {
        record
            .vars
            .iter()
            .any(|(c, v)| *c == code && matches!(v, DimValue::Int(i) if *i != 0))
    };
    let [single, first, second] = record.arrows.each_ref().map(|a| arrow(a.as_deref()));
    if is_on(SEPARATE_ARROWS) {
        style.arrow = first;
        style.arrow2 = (second != first).then_some(second);
    } else {
        style.arrow = single;
    }
    for (code, v) in &record.vars {
        apply(&mut style, *code, &value(v));
    }
    let ticks = record
        .vars
        .iter()
        .any(|(c, v)| *c == TICK_SIZE && matches!(v, DimValue::Real(r) if *r > 0.0));
    if ticks {
        style.arrow2 = None;
    }
    finish(&mut style);
    style.sanitized()
}

/// A style of the drawing and the record it was made from, without which what
/// a dimension changes cannot be told from what the style settled.
struct Known {
    style: DimStyle,
    record: DwgDimStyle,
}

/// The drawing's dimension styles by the handle of their record.
#[derive(Default)]
pub(super) struct DimStyles {
    table: Vec<Known>,
    by_handle: HashMap<DwgHandle, usize>,
    /// `Standard`, for a dimension whose style is not there.
    standard: DimStyle,
}

impl DimStyles {
    /// The style of a dimension that names `handle` and changes `overrides`
    /// in it. The changes are put in the style's record, which is then read
    /// as any other: variables that only mean something together (the plus and
    /// minus of a tolerance, the tick size and the arrowheads) are weighed
    /// together, wherever each comes from.
    pub(super) fn changed(
        &self,
        handle: Option<DwgHandle>,
        overrides: &DwgDimOverrides,
        text_styles: &Styles,
    ) -> Cow<'_, DimStyle> {
        let known = handle
            .and_then(|h| self.by_handle.get(&h))
            .and_then(|&i| self.table.get(i));
        if overrides.is_empty() {
            return Cow::Borrowed(known.map_or(&self.standard, |k| &k.style));
        }
        let standard = || {
            let mut named = self.table.iter().map(|k| &k.record);
            named.find(|r| r.name.trim().eq_ignore_ascii_case("Standard"))
        };
        let mut record = known.map(|k| &k.record).or_else(standard).map_or_else(
            || DwgDimStyle {
                handle: DwgHandle(0),
                name: self.standard.name.clone(),
                vars: Vec::new(),
                text_style: None,
                arrows: [None, None, None],
            },
            Clone::clone,
        );
        let own = record.vars.len();
        for (code, value) in &overrides.vars {
            match record.vars.iter_mut().find(|(c, _)| c == code) {
                Some((_, v)) => v.clone_from(value),
                None => record.vars.push((*code, value.clone())),
            }
        }
        // Those the record lacks in the order a record has them.
        if let Some(added) = record.vars.get_mut(own..) {
            added.sort_by_key(|(code, _)| *code);
        }
        record.text_style = overrides.text_style.or(record.text_style);
        for (arrow, changed) in record.arrows.iter_mut().zip(&overrides.arrows) {
            if let Some(name) = changed {
                *arrow = Some(name.clone()).filter(|n| !n.is_empty());
            }
        }
        Cow::Owned(style_of(&record, text_styles))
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
    let mut table: Vec<Known> = Vec::with_capacity(records.len());
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let mut by_handle = HashMap::new();
    for record in records {
        let style = style_of(record, styles);
        if style.name.is_empty() {
            continue;
        }
        let at = *by_name.entry(style.name.to_lowercase()).or_insert_with(|| {
            table.push(Known {
                style,
                record: record.clone(),
            });
            table.len() - 1
        });
        by_handle.insert(record.handle, at);
    }
    install(document, table.iter().map(|k| k.style.clone()).collect());
    DimStyles {
        table,
        by_handle,
        standard: document.dim_style().clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        ];
        let document = imported(&[record("Plans", vars, [None; 3])]);
        let style = document.dim_style_named("Plans").unwrap();
        assert_eq!(style.text_height, 3.5);
        assert_eq!(style.arrow_size, 2.0);
        assert_eq!(style.precision, 1);
        assert_eq!(style.post, "<> mm");
        assert!(style.text_frame && style.text_gap == 0.8);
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

    #[test]
    fn arrowheads_are_read_from_their_blocks() {
        let open = imported(&[record("A", vec![], [Some("_Open"), None, None])]);
        assert_eq!(open.dim_style_named("A").unwrap().arrow, Arrow::Open);
        let r14 = imported(&[record("A", vec![], [Some("OBLIQUE"), None, None])]);
        assert_eq!(r14.dim_style_named("A").unwrap().arrow, Arrow::Tick);
        let separate = vec![(173, DimValue::Int(1))];
        let two = imported(&[record(
            "B",
            separate,
            [None, Some("_ArchTick"), Some("_None")],
        )]);
        let style = two.dim_style_named("B").unwrap();
        assert_eq!(
            (style.arrow, style.arrow2),
            (Arrow::Tick, Some(Arrow::None))
        );
    }

    #[test]
    fn a_tick_size_draws_ticks_at_both_ends() {
        let vars = vec![(173, DimValue::Int(1)), (142, DimValue::Real(1.5))];
        let document = imported(&[record("T", vars, [None, Some("_Open"), Some("_Dot")])]);
        let style = document.dim_style_named("T").unwrap();
        assert_eq!((style.arrow, style.arrow2), (Arrow::Tick, None));
        assert_eq!(style.arrow_size, 1.5);
    }

    #[test]
    fn a_repeated_or_empty_name_is_left_out() {
        let document = imported(&[
            record("Plans", vec![], [None; 3]),
            record("PLANS", vec![], [None; 3]),
            record(" ", vec![], [None; 3]),
        ]);
        assert_eq!(document.dim_styles().len(), 2);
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
    fn an_override_is_weighed_with_the_styles_other_variables() {
        // A symmetrical tolerance whose plus changes is one no more.
        let tolerance = vec![
            (47, DimValue::Real(0.1)),
            (48, DimValue::Real(0.1)),
            (71, DimValue::Int(1)),
        ];
        let plans = [record("Plans", tolerance, [None; 3])];
        assert_eq!(changed(&plans, DwgDimOverrides::default()).tol_mode, 1);
        let style = changed(&plans, vars(vec![(47, DimValue::Real(0.2))]));
        assert_eq!(
            (style.tol_mode, style.tol_plus, style.tol_minus),
            (2, 0.2, 0.1)
        );
        // Fixed extension lines switched on: the length is the style's.
        let fixed = vec![(49, DimValue::Real(1.5)), (290, DimValue::Int(0))];
        let plans = [record("Plans", fixed, [None; 3])];
        let style = changed(&plans, vars(vec![(290, DimValue::Int(1))]));
        assert_eq!(style.ext_fixed, Some(1.5));
        // Without its ticks the style's own arrowheads are back.
        let ticks = vec![(41, DimValue::Real(3.0)), (142, DimValue::Real(1.0))];
        let plans = [record("Plans", ticks, [Some("_Open"), None, None])];
        let style = changed(&plans, vars(vec![(142, DimValue::Real(0.0))]));
        assert_eq!((style.arrow, style.arrow_size), (Arrow::Open, 3.0));
    }

    #[test]
    fn variables_the_record_lacks_are_put_in_its_order() {
        let plans = [record("Plans", vec![], [None; 3])];
        let own = vec![(290, DimValue::Int(0)), (49, DimValue::Real(1.5))];
        assert_eq!(changed(&plans, vars(own)).ext_fixed, None);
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
            (Arrow::Tick, Some(Arrow::Closed))
        );
        let closed = DwgDimOverrides {
            arrows: [name(""), None, None],
            ..DwgDimOverrides::default()
        };
        assert_eq!(changed(&plans, closed).arrow, Arrow::Closed);
    }
}
