//! Data fields in multiline text.
//!
//! As in AutoCAD, the contents hold a marker, `%<\_FldIdx N>%`, where a field
//! shows, and the entity keeps the fields themselves in [`MText::fields`]
//! (marker `N` is `fields[N]`). Layout draws each marker as its field's value;
//! any other `%<...>%` span is still skipped. The same field may be marked
//! more than once, and a field no marker names is dropped by
//! [`MText::prune_fields`].

use crate::block::{
    DataField, FieldContext, FieldRun, FieldText, FieldUpdate, MAX_FIELDS_PER_TEXT,
};
use crate::text::{parse, NodeKind};
use crate::Document;

use super::MText;

pub(crate) const PREFIX: &str = "%<\\_FldIdx ";
pub(crate) const SUFFIX: &str = ">%";

/// The marker for field `index`.
pub fn marker(index: usize) -> String {
    format!("{PREFIX}{index}{SUFFIX}")
}

/// The field a marker span names.
pub fn marker_index(span: &str) -> Option<usize> {
    span.strip_prefix(PREFIX)?
        .strip_suffix(SUFFIX)?
        .parse()
        .ok()
}

/// What each field of a text shows, by index. Shared by multiline and
/// single-line text, as the helpers below are.
pub(crate) fn values(fields: &[DataField]) -> Vec<String> {
    fields.iter().map(DataField::display).collect()
}

/// A text's fields as one text, for the checks and operations that work on
/// whole texts.
pub(crate) fn as_text(fields: &[DataField]) -> FieldText {
    FieldText::Runs(fields.iter().cloned().map(FieldRun::Field).collect())
}

/// The fields of `text` (as [`as_text`] gives them, possibly changed).
pub(crate) fn from_text(text: FieldText) -> Option<Vec<DataField>> {
    match text {
        FieldText::Runs(runs) => Some(
            runs.into_iter()
                .filter_map(|r| match r {
                    FieldRun::Field(f) => Some(f),
                    FieldRun::Literal(_) => None,
                })
                .collect(),
        ),
        FieldText::Literal(_) => None,
    }
}

/// A text's fields brought up to date.
pub(crate) fn evaluated(
    fields: &[DataField],
    doc: &Document,
    context: &FieldContext,
) -> Vec<DataField> {
    from_text(as_text(fields).evaluated(doc, context)).unwrap_or_else(|| fields.to_vec())
}

impl MText {
    /// What each field shows, by index.
    pub fn field_values(&self) -> Vec<String> {
        values(&self.fields)
    }

    /// The fields as one text, for the checks and operations that work on
    /// whole texts.
    pub fn fields_as_text(&self) -> FieldText {
        as_text(&self.fields)
    }

    /// Put `field` in the text at byte `at` (a character boundary outside
    /// any control) and give back its index; `None` if the position is not
    /// valid or the text holds as many fields as it may.
    pub fn insert_field(&mut self, at: usize, field: DataField) -> Option<usize> {
        if !self.contents.is_char_boundary(at) || self.fields.len() >= MAX_FIELDS_PER_TEXT {
            return None;
        }
        let index = self.fields.len();
        self.contents.insert_str(at, &marker(index));
        self.fields.push(field);
        Some(index)
    }

    /// The marker spans in the contents: their byte ranges and the index each
    /// names (`None` for a marker that points at nothing).
    fn markers(&self) -> Vec<(std::ops::Range<usize>, Option<usize>)> {
        let Ok(parsed) = parse(&self.contents) else {
            return Vec::new();
        };
        parsed
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Field)
            .filter_map(|n| {
                let span = self.contents.get(n.source.clone())?;
                marker_index(span)
                    .map(|i| (n.source.clone(), Some(i).filter(|i| *i < self.fields.len())))
            })
            .collect()
    }

    /// Where each field shows in the contents: the byte range of every
    /// marker that names a field.
    pub fn field_spans(&self) -> Vec<std::ops::Range<usize>> {
        self.markers()
            .into_iter()
            .filter(|(_, index)| index.is_some())
            .map(|(range, _)| range)
            .collect()
    }

    /// Drop the fields no marker names and number the rest in the order they
    /// first appear. Markers that name no field are left as they are.
    pub fn prune_fields(&mut self) {
        let markers = self.markers();
        let mut order: Vec<usize> = Vec::new();
        for (_, index) in &markers {
            if let Some(i) = index {
                if !order.contains(i) {
                    order.push(*i);
                }
            }
        }
        if order.len() == self.fields.len() && order.iter().enumerate().all(|(n, i)| n == *i) {
            return;
        }
        let mut contents = self.contents.clone();
        for (range, index) in markers.iter().rev() {
            if let Some(i) = index {
                let new = order.iter().position(|o| o == i).unwrap_or(0);
                contents.replace_range(range.clone(), &marker(new));
            }
        }
        self.fields = order.iter().map(|i| self.fields[*i].clone()).collect();
        self.contents = contents;
    }

    /// The fields replaced by those of `text` (as [`Self::fields_as_text`]
    /// gives them, possibly changed).
    pub(crate) fn set_fields_from(&mut self, text: FieldText) {
        if let Some(fields) = from_text(text) {
            self.fields = fields;
        }
    }

    /// The text with every field brought up to date.
    pub fn evaluated(&self, doc: &Document, context: &FieldContext) -> MText {
        let mut text = self.clone();
        text.fields = evaluated(&self.fields, doc, context);
        text
    }

    /// The contents with each marker replaced by what its field shows, for
    /// files that have no data fields. The value is written as plain text:
    /// its backslashes and braces are escaped.
    pub fn flattened_contents(&self) -> String {
        let mut contents = self.contents.clone();
        for (range, index) in self.markers().into_iter().rev() {
            if let Some(i) = index {
                let shown = self.fields[i].display();
                let mut plain = String::with_capacity(shown.len());
                for c in shown.chars() {
                    if matches!(c, '\\' | '{' | '}') {
                        plain.push('\\');
                    }
                    plain.push(c);
                }
                contents.replace_range(range, &plain);
            }
        }
        contents
    }

    /// Count what an update of this text did, into `update`.
    pub(crate) fn tally(&self, after: &MText, update: &mut FieldUpdate) {
        tally_fields(&self.fields, &after.fields, update);
    }
}

/// Count what an update of a text's fields did, into `update`.
pub(crate) fn tally_fields(before: &[DataField], after: &[DataField], update: &mut FieldUpdate) {
    update.found += before.len();
    update.failed += after
        .iter()
        .filter(|f| f.status == crate::block::FieldStatus::EvaluationFailed)
        .count();
    update.changed += before.iter().zip(after).filter(|(a, b)| a != b).count();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{FieldStatus, FieldValue};
    use crate::{Point, TextStyleId};

    fn text(contents: &str) -> MText {
        MText::new(Point::new(0.0, 0.0), 2.5, contents, TextStyleId::STANDARD)
    }

    fn shown(v: &str) -> DataField {
        DataField::new("AcVar", "x", Some(FieldValue::Text(v.into())))
    }

    #[test]
    fn a_marker_round_trips_and_other_spans_are_not_markers() {
        assert_eq!(marker_index(&marker(12)), Some(12));
        assert_eq!(marker_index("%<\\AcVar Date>%"), None);
        assert_eq!(marker_index("%<\\_FldIdx x>%"), None);
    }

    #[test]
    fn inserting_puts_a_marker_at_the_place_and_keeps_the_field() {
        let mut t = text("ab");
        assert_eq!(t.insert_field(1, shown("F")), Some(0));
        assert_eq!(t.contents, format!("a{}b", marker(0)));
        assert_eq!(t.field_values(), ["F"]);
        assert_eq!(t.insert_field(99, shown("G")), None, "past the end");
    }

    #[test]
    fn field_spans_are_the_markers_that_name_a_field() {
        let mut t = text(&format!("a{}b{}", marker(0), marker(5)));
        t.fields = vec![shown("x")];
        let spans = t.field_spans();
        assert_eq!(spans.len(), 1, "the marker for no field is not a field");
        assert_eq!(&t.contents[spans[0].clone()], marker(0));
    }

    /// The boxes a field is painted on, as the editor asks for them.
    fn field_boxes(t: &MText) -> Vec<crate::text::SelectionRect> {
        let layout = crate::text::layout_text(t, &crate::TextStyle::standard());
        t.field_spans()
            .iter()
            .flat_map(|s| {
                let from = layout.caret_at(s.start, false).unwrap();
                let to = layout.caret_at(s.end, true).unwrap();
                layout.selection_rects(from, to)
            })
            .collect()
    }

    #[test]
    fn a_fields_block_covers_the_field_alone_not_the_text_typed_after_it() {
        let mut t = text(&format!(r"The date is: {}\Pe\Peee\Pe", marker(0)));
        t.fields = vec![shown("11/1/2026")];
        let layout = crate::text::layout_text(&t, &crate::TextStyle::standard());
        let boxes = field_boxes(&t);
        assert_eq!(boxes.len(), 1, "one line holds the field");
        // The block is on the first line: above the second line's baseline.
        assert!(boxes[0].bottom > layout.lines[1].baseline);
        // It ends where the field's text ends, before anything typed later.
        let typed = crate::text::layout_text(
            &text("The date is: 11/1/2026"),
            &crate::TextStyle::standard(),
        );
        let end = typed.glyphs.last().map(|g| g.x).unwrap_or(0.0);
        assert!(boxes[0].x1 >= end && boxes[0].x1 < end + 3.0 * 2.5);
    }

    #[test]
    fn pruning_drops_unused_fields_and_renumbers_the_rest_in_order() {
        let mut t = text(&format!("{}x{}", marker(2), marker(0)));
        t.fields = vec![shown("a"), shown("b"), shown("c")];
        t.prune_fields();
        assert_eq!(t.field_values(), ["c", "a"]);
        assert_eq!(t.contents, format!("{}x{}", marker(0), marker(1)));
    }

    #[test]
    fn pruning_keeps_a_field_marked_twice_once() {
        let mut t = text(&format!("{}{}", marker(0), marker(0)));
        t.fields = vec![shown("a")];
        t.prune_fields();
        assert_eq!(t.fields.len(), 1);
        assert_eq!(t.contents, format!("{}{}", marker(0), marker(0)));
    }

    #[test]
    fn pruning_a_tidy_text_changes_nothing() {
        let mut t = text(&format!("a{}", marker(0)));
        t.fields = vec![shown("a")];
        let before = t.clone();
        t.prune_fields();
        assert_eq!(t, before);
    }

    #[test]
    fn flattening_writes_the_values_as_plain_text() {
        let mut t = text(&format!("a {} b {{", marker(0)));
        t.fields = vec![shown("C:\\x{y}")];
        assert_eq!(t.flattened_contents(), "a C:\\\\x\\{y\\} b {");
        t.fields.clear();
        assert_eq!(
            t.flattened_contents(),
            t.contents,
            "a dangling marker stays"
        );
    }

    #[test]
    fn evaluating_updates_the_fields_and_leaves_the_rest() {
        let mut t = text(&format!("File {}", marker(0)));
        t.fields = vec![DataField::file_name()];
        let ctx = FieldContext {
            file_name: Some("plan.lcad".into()),
            ..FieldContext::default()
        };
        let after = t.evaluated(&Document::default(), &ctx);
        assert_eq!(after.contents, t.contents);
        assert_eq!(after.field_values(), ["plan.lcad"]);
        assert_eq!(after.fields[0].status, FieldStatus::Success);
    }
}
