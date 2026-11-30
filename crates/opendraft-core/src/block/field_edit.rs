//! Typing in a value made of text and data fields, as AutoCAD does: a field
//! is one unit, shown by its value. The caret never stops inside it, an
//! edit that touches any of it takes it away whole, and text may be typed
//! right before or after it. Positions are in characters of the value as
//! shown (each field by its value).

use std::ops::Range;

use super::{DataField, FieldRun, FieldText};

/// The runs of `text`, none of them empty.
pub fn runs_of(text: &FieldText) -> Vec<FieldRun> {
    match text {
        FieldText::Literal(s) if s.is_empty() => Vec::new(),
        FieldText::Literal(s) => vec![FieldRun::Literal(s.clone())],
        FieldText::Runs(runs) => tidy(runs.clone()),
    }
}

/// `runs` as a value: plain text when it holds no field.
pub fn text_of(runs: &[FieldRun]) -> FieldText {
    if runs.iter().any(|r| matches!(r, FieldRun::Field(_))) {
        FieldText::Runs(runs.to_vec())
    } else {
        FieldText::Literal(shown(runs))
    }
}

fn run_text(run: &FieldRun) -> String {
    match run {
        FieldRun::Literal(s) => s.clone(),
        FieldRun::Field(f) => f.display(),
    }
}

/// The value as it reads, each field by its value.
pub fn shown(runs: &[FieldRun]) -> String {
    runs.iter().map(run_text).collect()
}

/// Where each field is in [`shown`], in characters.
pub fn field_spans(runs: &[FieldRun]) -> Vec<Range<usize>> {
    let mut at = 0;
    let mut spans = Vec::new();
    for run in runs {
        let len = run_text(run).chars().count();
        if matches!(run, FieldRun::Field(_)) {
            spans.push(at..at + len);
        }
        at += len;
    }
    spans
}

/// The caret `at` kept out of a field: moved to the field's end when it
/// moved right from `from`, to its start otherwise.
pub fn snapped(spans: &[Range<usize>], at: usize, from: usize) -> usize {
    spans
        .iter()
        .find(|s| s.start < at && at < s.end)
        .map_or(at, |s| if at >= from { s.end } else { s.start })
}

/// `runs` after the text they show was edited into `new`, the caret ending
/// at `caret` (which places the edit when the change alone could be read
/// two ways). A field the edit touches goes whole; one it does not touch
/// stays a field. Typing inside a field (which the caret should not allow)
/// puts the text after it.
pub fn edited(runs: &[FieldRun], new: &str, caret: usize) -> Vec<FieldRun> {
    edited_at(runs, new, caret).0
}

/// As [`edited`], with where the caret goes: after what was typed, which
/// starts where the first field taken away started.
pub fn edited_at(runs: &[FieldRun], new: &str, caret: usize) -> (Vec<FieldRun>, usize) {
    let old: Vec<char> = shown(runs).chars().collect();
    let new: Vec<char> = new.chars().collect();
    let caret = caret.min(new.len());
    let mut suffix = 0;
    while suffix < old.len()
        && suffix < new.len() - caret
        && old[old.len() - 1 - suffix] == new[new.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let mut prefix = 0;
    while prefix < old.len() - suffix && prefix < new.len() - suffix && old[prefix] == new[prefix] {
        prefix += 1;
    }
    let (a, b) = (prefix, old.len() - suffix);
    let typed: String = new[prefix..new.len() - suffix].iter().collect();
    let typed_len = typed.chars().count();
    let mut lands = a;

    let mut out = Vec::new();
    let mut put = Some(typed);
    let mut at = 0;
    for run in runs {
        match run {
            FieldRun::Literal(s) => {
                let mut kept = String::new();
                for c in s.chars() {
                    if at == a {
                        if let Some(t) = put.take() {
                            kept.push_str(&t);
                        }
                    }
                    if !(a <= at && at < b) {
                        kept.push(c);
                    }
                    at += 1;
                }
                out.push(FieldRun::Literal(kept));
            }
            FieldRun::Field(f) => {
                let span = at..at + f.display().chars().count();
                if at == a {
                    if let Some(t) = put.take() {
                        out.push(FieldRun::Literal(t));
                    }
                }
                let inside = a == b && span.start < a && a < span.end;
                let touched = a < b && a < span.end && b > span.start;
                if touched {
                    lands = lands.min(span.start);
                } else {
                    out.push(run.clone());
                }
                if inside {
                    lands = span.end;
                    if let Some(t) = put.take() {
                        out.push(FieldRun::Literal(t));
                    }
                }
                at = span.end;
            }
        }
    }
    if let Some(t) = put {
        out.push(FieldRun::Literal(t));
    }
    (tidy(out), lands + typed_len)
}

/// `runs` with `field` put in at character `at` (after a field `at` falls
/// inside).
pub fn with_field(runs: &[FieldRun], at: usize, field: DataField) -> Vec<FieldRun> {
    let at = snapped(&field_spans(runs), at, 0).max(at);
    let mut out = Vec::new();
    let mut put = Some(field);
    let mut pos = 0;
    for run in runs {
        let len = run_text(run).chars().count();
        match run {
            FieldRun::Literal(s) if pos < at && at < pos + len => {
                let cut = s.char_indices().nth(at - pos).map_or(s.len(), |(i, _)| i);
                out.push(FieldRun::Literal(s[..cut].to_owned()));
                out.extend(put.take().map(FieldRun::Field));
                out.push(FieldRun::Literal(s[cut..].to_owned()));
            }
            _ => {
                if pos == at {
                    out.extend(put.take().map(FieldRun::Field));
                }
                out.push(run.clone());
            }
        }
        pos += len;
    }
    out.extend(put.map(FieldRun::Field));
    tidy(out)
}

/// No empty text, and neighbouring texts joined.
fn tidy(runs: Vec<FieldRun>) -> Vec<FieldRun> {
    let mut out: Vec<FieldRun> = Vec::new();
    for run in runs {
        match (run, out.last_mut()) {
            (FieldRun::Literal(s), _) if s.is_empty() => {}
            (FieldRun::Literal(s), Some(FieldRun::Literal(last))) => last.push_str(&s),
            (run, _) => out.push(run),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::FieldValue;

    fn field(value: &str) -> DataField {
        DataField::new("AcVar", value, Some(FieldValue::Text(value.into())))
    }

    fn lit(s: &str) -> FieldRun {
        FieldRun::Literal(s.into())
    }

    fn f(value: &str) -> FieldRun {
        FieldRun::Field(field(value))
    }

    /// "Room " + field "12" + " A": shown "Room 12 A", the field at 5..7.
    fn value() -> Vec<FieldRun> {
        vec![lit("Room "), f("12"), lit(" A")]
    }

    #[test]
    fn a_field_reads_as_its_value_and_has_its_place() {
        assert_eq!(shown(&value()), "Room 12 A");
        assert_eq!(field_spans(&value()), vec![5..7]);
    }

    #[test]
    fn text_typed_right_after_or_before_a_field_keeps_the_field() {
        assert_eq!(edited(&[f("12")], "12m", 3), [f("12"), lit("m")]);
        // "1" typed before "12": read with the caret, not as "1" inside.
        assert_eq!(edited(&[f("12")], "112", 1), [lit("1"), f("12")]);
        assert_eq!(
            edited(&value(), "Room 12 AB", 10),
            [lit("Room "), f("12"), lit(" AB")]
        );
    }

    #[test]
    fn deleting_any_of_a_field_takes_it_whole() {
        // Backspace just after the field: the caret goes where it began.
        assert_eq!(
            edited_at(&value(), "Room 1 A", 6),
            (vec![lit("Room  A")], 5)
        );
        // Delete just before it.
        assert_eq!(edited(&value(), "Room 2 A", 5), [lit("Room  A")]);
        // A selection over part of it, typed over.
        assert_eq!(edited_at(&value(), "Rox2 A", 3), (vec![lit("Rox A")], 3));
    }

    #[test]
    fn an_edit_away_from_the_field_leaves_it() {
        assert_eq!(
            edited(&value(), "Rom 12 A", 2),
            [lit("Rom "), f("12"), lit(" A")]
        );
    }

    #[test]
    fn typing_inside_a_field_goes_after_it() {
        assert_eq!(
            edited_at(&value(), "Room 1x2 A", 7),
            (vec![lit("Room "), f("12"), lit("x A")], 8)
        );
    }

    #[test]
    fn the_caret_jumps_over_a_field() {
        let spans = field_spans(&value());
        assert_eq!(snapped(&spans, 6, 5), 7, "moving right");
        assert_eq!(snapped(&spans, 6, 7), 5, "moving left");
        assert_eq!(snapped(&spans, 5, 4), 5, "at its edge it stays");
    }

    #[test]
    fn a_field_goes_in_at_the_caret() {
        assert_eq!(
            with_field(&[lit("ab")], 1, field("X")),
            [lit("a"), f("X"), lit("b")]
        );
        assert_eq!(with_field(&[], 0, field("X")), [f("X")]);
        assert_eq!(
            with_field(&value(), 6, field("X")),
            [lit("Room "), f("12"), f("X"), lit(" A")],
            "after a field the caret is inside"
        );
    }

    #[test]
    fn a_value_with_no_field_is_plain_text() {
        assert_eq!(
            text_of(&[lit("a"), lit("b")]),
            FieldText::Literal("ab".into())
        );
        assert!(matches!(text_of(&value()), FieldText::Runs(_)));
        assert_eq!(runs_of(&FieldText::Literal(String::new())), []);
    }
}
