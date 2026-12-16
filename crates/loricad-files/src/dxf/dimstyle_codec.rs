//! The dimension style variables as DXF group codes, in both directions: a
//! DIMSTYLE table record carries them, and a dimension carries the ones it
//! overrides as `ACAD`/`DSTYLE` extended data. Only the variables
//! `DimStyle` keeps are here; the rest of a record is AutoCAD's defaults on
//! the way out and ignored on the way in. The arrowheads and the text style,
//! which are handles, are the readers' (`dimstyle_import`) and the writer's
//! (`write2000/arrows.rs`, `write2000/dimension.rs`).

use loricad_core::aci::{aci_rgb, nearest_aci};
use loricad_core::{AngleFormat, Arrow, Color, DimStyle, Document, LengthFormat};

/// A variable's value as it is written.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Real(f64),
    Int(i64),
    Text(String),
}

struct Entry {
    /// The DIMSTYLE group code (also the code in extended data).
    code: i32,
    get: fn(&DimStyle) -> Value,
    set: fn(&mut DimStyle, &Value),
}

fn real(v: &Value) -> Option<f64> {
    match v {
        Value::Real(r) => Some(*r),
        Value::Int(i) => Some(*i as f64),
        Value::Text(_) => None,
    }
}

fn int(v: &Value) -> Option<i64> {
    match v {
        Value::Int(i) => Some(*i),
        Value::Real(r) if r.fract() == 0.0 => Some(*r as i64),
        _ => None,
    }
}

fn flag(on: bool) -> Value {
    Value::Int(i64::from(on))
}

/// A table of one variable per line: its group code, how to read it from the
/// style and how to put a value into it.
macro_rules! entries {
    ($( $code:literal => |$g:ident| $get:expr, |$s:ident, $v:ident| $set:expr; )*) => {
        const ENTRIES: &[Entry] = &[
            $( Entry {
                code: $code,
                get: |$g| $get,
                set: |$s, $v| $set,
            }, )*
        ];
    };
}

entries! {
    3 => |d| Value::Text(d.post.clone()), |s, v| if let Value::Text(t) = v { s.post = t.clone() };
    4 => |d| Value::Text(d.alt_post.clone()), |s, v| if let Value::Text(t) = v { s.alt_post = t.clone() };
    40 => |d| Value::Real(d.scale), |s, v| if let Some(r) = real(v) { s.scale = r };
    41 => |d| Value::Real(d.arrow_size), |s, v| if let Some(r) = real(v) { s.arrow_size = r };
    42 => |d| Value::Real(d.ext_offset), |s, v| if let Some(r) = real(v) { s.ext_offset = r };
    43 => |d| Value::Real(d.baseline_spacing), |s, v| if let Some(r) = real(v) { s.baseline_spacing = r };
    44 => |d| Value::Real(d.ext_extend), |s, v| if let Some(r) = real(v) { s.ext_extend = r };
    45 => |d| Value::Real(d.round_to), |s, v| if let Some(r) = real(v) { s.round_to = r };
    75 => |d| flag(d.suppress_ext[0]), |s, v| if let Some(i) = int(v) { s.suppress_ext[0] = i != 0 };
    76 => |d| flag(d.suppress_ext[1]), |s, v| if let Some(i) = int(v) { s.suppress_ext[1] = i != 0 };
    73 => |d| flag(d.inside_horizontal), |s, v| if let Some(i) = int(v) { s.inside_horizontal = i != 0 };
    74 => |d| flag(d.outside_horizontal), |s, v| if let Some(i) = int(v) { s.outside_horizontal = i != 0 };
    77 => |d| Value::Int(i64::from(d.text_above)), |s, v| if let Some(i) = int(v) { s.text_above = i.clamp(0, 4) as u8 };
    78 => |d| Value::Int(if d.trim_zeros { 8 } else { 0 }), |s, v| if let Some(i) = int(v) { s.trim_zeros = i & 8 != 0 };
    90 => |d| Value::Int(i64::from(d.arc_symbol)), |s, v| if let Some(i) = int(v) { s.arc_symbol = i.clamp(0, 2) as u8 };
    140 => |d| Value::Real(d.text_height), |s, v| if let Some(r) = real(v) { s.text_height = r };
    141 => |d| Value::Real(d.centre_mark), |s, v| if let Some(r) = real(v) { s.centre_mark = r };
    // Read only. Ticks are written as their block, as AutoCAD does: it does
    // not draw a size of them on an angular dimension.
    142 => |_d| Value::Real(0.0),
        |s, v| if let Some(r) = real(v) { if r > 0.0 { s.arrow = Arrow::Tick; s.arrow_size = r } };
    144 => |d| Value::Real(d.linear_factor), |s, v| if let Some(r) = real(v) { s.linear_factor = r };
    // A gap below zero is how AutoCAD says "box the text".
    147 => |d| Value::Real(if d.text_frame { -d.text_gap } else { d.text_gap }),
        |s, v| if let Some(r) = real(v) { s.text_gap = r.abs(); s.text_frame = r < 0.0 };
    143 => |d| Value::Real(d.alt_factor), |s, v| if let Some(r) = real(v) { s.alt_factor = r };
    146 => |d| Value::Real(d.tol_scale), |s, v| if let Some(r) = real(v) { s.tol_scale = r };
    47 => |d| Value::Real(d.tol_plus), |s, v| if let Some(r) = real(v) { s.tol_plus = r };
    48 => |d| Value::Real(if d.tol_mode == 1 { d.tol_plus } else { d.tol_minus }),
        |s, v| if let Some(r) = real(v) { s.tol_minus = r };
    49 => |d| Value::Real(d.ext_fixed.unwrap_or(0.0)),
        |s, v| if let Some(r) = real(v) { if r > 0.0 { s.ext_fixed = Some(r) } };
    69 => |d| Value::Int(match (d.text_fill, d.text_fill_color) { (false, _) => 0, (_, None) => 1, _ => 2 }),
        |s, v| if let Some(i) = int(v) {
            s.text_fill = i != 0;
            s.text_fill_color = (i == 2).then(|| s.text_fill_color.unwrap_or(Color::Foreground));
        };
    // `DIMTFILLCLR`, after 69. A table record's flags are under 70 too, before
    // it, when there is no colour to change.
    70 => |d| Value::Int(d.text_fill_color.map_or(0, color_index)),
        |s, v| if let (Some(_), Some(i)) = (s.text_fill_color, int(v)) {
            s.text_fill_color = Some(index_color(i));
        };
    71 => |d| flag(matches!(d.tol_mode, 1 | 2)),
        |s, v| if let Some(i) = int(v) {
            if i != 0 { if s.tol_mode != 3 { s.tol_mode = 2 } }
            else if matches!(s.tol_mode, 1 | 2) { s.tol_mode = 0 }
        };
    72 => |d| flag(d.tol_mode == 3),
        |s, v| if let Some(i) = int(v) {
            if i != 0 { s.tol_mode = 3 } else if s.tol_mode == 3 { s.tol_mode = 0 }
        };
    170 => |d| flag(d.alt_on), |s, v| if let Some(i) = int(v) { s.alt_on = i != 0 };
    171 => |d| Value::Int(i64::from(d.alt_precision)), |s, v| if let Some(i) = int(v) { s.alt_precision = i.clamp(0, 8) as u8 };
    272 => |d| Value::Int(i64::from(d.tol_precision)), |s, v| if let Some(i) = int(v) { s.tol_precision = i.clamp(0, 8) as u8 };
    290 => |d| flag(d.ext_fixed.is_some()), |s, v| if let Some(i) = int(v) { if i == 0 { s.ext_fixed = None } };
    172 => |d| flag(d.force_line), |s, v| if let Some(i) = int(v) { s.force_line = i != 0 };
    174 => |d| flag(d.text_inside), |s, v| if let Some(i) = int(v) { s.text_inside = i != 0 };
    179 => |d| Value::Int(i64::from(d.angle_precision)), |s, v| if let Some(i) = int(v) { s.angle_precision = i.clamp(0, 8) as u8 };
    271 => |d| Value::Int(i64::from(d.precision)), |s, v| if let Some(i) = int(v) { s.precision = i.clamp(0, 8) as u8 };
    275 => |d| Value::Int(d.angle_format.code()),
        |s, v| if let Some(f) = int(v).and_then(AngleFormat::from_code) { s.angle_format = f };
    277 => |d| Value::Int(d.length_format.code()),
        |s, v| if let Some(f) = int(v).and_then(LengthFormat::from_code) { s.length_format = f };
    278 => |d| Value::Int(i64::from(u32::from(d.decimal_separator))),
        |s, v| if let Some(c) = int(v).and_then(|i| u32::try_from(i).ok()).and_then(char::from_u32) {
            if c != '\0' { s.decimal_separator = c }
        };
    279 => |d| Value::Int(i64::from(d.text_move)), |s, v| if let Some(i) = int(v) { s.text_move = i.clamp(0, 2) as u8 };
    280 => |d| Value::Int(i64::from(d.text_just)), |s, v| if let Some(i) = int(v) { s.text_just = i.clamp(0, 4) as u8 };
    281 => |d| flag(d.suppress_line[0]), |s, v| if let Some(i) = int(v) { s.suppress_line[0] = i != 0 };
    282 => |d| flag(d.suppress_line[1]), |s, v| if let Some(i) = int(v) { s.suppress_line[1] = i != 0 };
    283 => |d| Value::Int(i64::from(d.tol_just)), |s, v| if let Some(i) = int(v) { s.tol_just = i.clamp(0, 2) as u8 };
    289 => |d| Value::Int(i64::from(d.fit)), |s, v| if let Some(i) = int(v) { s.fit = i.clamp(0, 3) as u8 };
}

fn color_index(color: Color) -> i64 {
    match color {
        Color::Foreground => 7,
        Color::Rgb(r, g, b) => i64::from(nearest_aci((r, g, b))),
    }
}

/// ByLayer and ByBlock, which a mask cannot be here, come in as the
/// foreground.
fn index_color(index: i64) -> Color {
    match u8::try_from(index) {
        Ok(0 | 7) | Err(_) => Color::Foreground,
        Ok(i) => {
            let (r, g, b) = aci_rgb(i);
            Color::Rgb(r, g, b)
        }
    }
}

/// A fill colour (70) is written only when there is one, as the table
/// record's flags have the same code.
fn written(entry: &&Entry, style: &DimStyle) -> bool {
    match entry.code {
        70 => style.text_fill_color.is_some(),
        _ => true,
    }
}

/// Whether the two arrowheads differ (`DIMSAH`).
pub(super) fn separate_arrows(style: &DimStyle) -> bool {
    style.arrow2.is_some_and(|second| second != style.arrow)
}

/// Every variable of `style` as (group code, value).
pub(super) fn codes(style: &DimStyle) -> Vec<(i32, Value)> {
    ENTRIES
        .iter()
        .filter(|e| written(e, style))
        .map(|e| (e.code, (e.get)(style)))
        .collect()
}

/// The variables in which `style` differs from `base`: what a dimension
/// overrides.
pub(super) fn differences(style: &DimStyle, base: &DimStyle) -> Vec<(i32, Value)> {
    ENTRIES
        .iter()
        .filter(|e| written(e, style))
        .filter_map(|e| {
            let (mine, theirs) = ((e.get)(style), (e.get)(base));
            (mine != theirs).then_some((e.code, mine))
        })
        .collect()
}

/// Put a value read under `code` into `style`; false for a code that is not
/// one of the variables kept.
pub(crate) fn apply(style: &mut DimStyle, code: i32, value: &Value) -> bool {
    match ENTRIES.iter().find(|e| e.code == code) {
        Some(entry) => {
            (entry.set)(style, value);
            true
        }
        None => false,
    }
}

/// Settle what depends on several variables after they are all set: a
/// tolerance with equal plus and minus is a symmetrical one.
pub(crate) fn finish(style: &mut DimStyle) {
    if style.tol_mode == 2 && (style.tol_plus - style.tol_minus).abs() < 1e-12 {
        style.tol_mode = 1;
    }
}

/// Put a file's dimension style table in the drawing, `Standard` first and
/// current (one is added when the file has none). An empty table leaves the
/// drawing's own.
pub(crate) fn install(document: &mut Document, mut table: Vec<DimStyle>) {
    if table.is_empty() {
        return;
    }
    match table
        .iter()
        .position(|s| s.name.eq_ignore_ascii_case("Standard"))
    {
        Some(0) => {}
        Some(i) => {
            let standard = table.remove(i);
            table.insert(0, standard);
        }
        None => table.insert(0, DimStyle::default()),
    }
    let current = table[0].clone();
    document.set_dim_styles(table, current);
}

/// The text of a variable as a group value.
pub(super) fn text_of(value: &Value) -> String {
    match value {
        Value::Real(r) => r.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Text(t) => t.clone(),
    }
}

/// The value group in extended data for a variable: 1040 real, 1070 integer
/// or 1000 string.
pub(super) fn xdata_code(value: &Value) -> i32 {
    match value {
        Value::Real(_) => 1040,
        Value::Int(_) => 1070,
        Value::Text(_) => 1000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom() -> DimStyle {
        DimStyle {
            scale: 2.0,
            arrow_size: 1.5,
            text_height: 3.5,
            text_gap: 0.9,
            text_above: 0,
            text_just: 4,
            text_move: 2,
            fit: 1,
            precision: 4,
            trim_zeros: true,
            decimal_separator: ',',
            post: "<> mm".to_owned(),
            length_format: LengthFormat::Architectural,
            angle_format: AngleFormat::Radians,
            angle_precision: 3,
            suppress_ext: [true, false],
            suppress_line: [false, true],
            centre_mark: -2.0,
            baseline_spacing: 7.0,
            tol_mode: 2,
            tol_plus: 0.1,
            tol_minus: 0.05,
            tol_scale: 0.7,
            tol_precision: 3,
            tol_just: 2,
            alt_on: true,
            alt_factor: 2.0,
            alt_precision: 1,
            alt_post: "in".to_owned(),
            text_frame: true,
            text_fill: true,
            text_fill_color: Some(Color::Rgb(255, 255, 0)),
            ext_fixed: Some(1.5),
            linear_factor: 25.4,
            round_to: 0.5,
            ..DimStyle::default()
        }
    }

    #[test]
    fn every_variable_survives_a_round_trip() {
        let wanted = custom();
        let mut back = DimStyle::default();
        for (code, value) in codes(&wanted) {
            assert!(apply(&mut back, code, &value), "{code}");
        }
        finish(&mut back);
        assert_eq!(back, wanted);
        // Equal plus and minus read back as a symmetrical tolerance.
        let mut same = DimStyle {
            tol_mode: 1,
            tol_plus: 0.2,
            ..DimStyle::default()
        };
        let mut again = DimStyle::default();
        for (code, value) in codes(&same) {
            apply(&mut again, code, &value);
        }
        finish(&mut again);
        same.tol_minus = 0.2;
        assert_eq!(
            (again.tol_mode, again.tol_plus, again.tol_minus),
            (1, 0.2, 0.2)
        );
    }

    #[test]
    fn a_tick_size_is_read_and_never_written() {
        let mut ticks = DimStyle::default();
        apply(&mut ticks, 142, &Value::Real(1.5));
        assert_eq!((ticks.arrow, ticks.arrow_size), (Arrow::Tick, 1.5));
        assert!(codes(&ticks).contains(&(142, Value::Real(0.0))));
    }

    #[test]
    fn only_the_differences_are_listed() {
        let base = DimStyle::default();
        assert!(differences(&base, &base).is_empty());
        let mut tall = base.clone();
        tall.text_height = 5.0;
        assert_eq!(differences(&tall, &base), [(140, Value::Real(5.0))]);
    }

    #[test]
    fn a_table_records_flags_are_not_a_fill_colour() {
        let mut s = DimStyle::default();
        for (code, value) in [(70, 64), (69, 1)] {
            apply(&mut s, code, &Value::Int(value));
        }
        assert_eq!((s.text_fill, s.text_fill_color), (true, None));
        assert!(codes(&s).iter().all(|(code, _)| *code != 70));
        for (code, value) in [(70, 0), (69, 2), (70, 2)] {
            apply(&mut s, code, &Value::Int(value));
        }
        assert_eq!(s.text_fill_color, Some(Color::Rgb(255, 255, 0)));
    }

    #[test]
    fn unknown_codes_and_wrong_kinds_change_nothing() {
        let mut s = DimStyle::default();
        assert!(!apply(&mut s, 9999, &Value::Int(1)));
        // A wrong kind of value changes nothing.
        let before = s.clone();
        apply(&mut s, 140, &Value::Text("x".to_owned()));
        assert_eq!(s, before);
    }
}
