//! The DWG dimension style table, put in the drawing through the same table
//! of variables the DXF reader uses (`dxf::dimstyle_codec`). What DXF reads
//! from names, DWG reads from handles: the arrowhead blocks and the text
//! style.

use std::collections::HashMap;

use loricad_core::{Arrow, DimStyle, Document};
use loricad_dwg::{DimValue, DwgDimStyle, DwgHandle};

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

/// The drawing's dimension styles by the handle of their record.
#[derive(Default)]
pub(super) struct DimStyles {
    by_handle: HashMap<DwgHandle, DimStyle>,
    /// `Standard`, for a dimension whose style is not there.
    standard: DimStyle,
}

impl DimStyles {
    pub(super) fn get(&self, handle: Option<DwgHandle>) -> &DimStyle {
        handle
            .and_then(|h| self.by_handle.get(&h))
            .unwrap_or(&self.standard)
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
    let mut table: Vec<DimStyle> = Vec::with_capacity(records.len());
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let mut by_handle = HashMap::new();
    for record in records {
        let style = style_of(record, styles);
        if style.name.is_empty() {
            continue;
        }
        let at = *by_name.entry(style.name.to_lowercase()).or_insert_with(|| {
            table.push(style);
            table.len() - 1
        });
        by_handle.insert(record.handle, table[at].clone());
    }
    install(document, table);
    DimStyles {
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
}
