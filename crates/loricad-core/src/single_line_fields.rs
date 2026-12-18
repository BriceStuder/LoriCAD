//! Data fields in single-line text.
//!
//! As in multiline text (see `mtext/fields.rs`), the contents hold a marker,
//! `%<\_FldIdx N>%`, where a field shows, and the text keeps the fields in
//! [`SingleLineText::fields`]. The words of a single-line text are plain (a
//! backslash is a backslash), so a marker is found by its spelling alone.
//! A marker that names no field is not drawn, as in multiline text.
//!
//! On its way to the text engine (the projection) and back from the editor,
//! each marker stands for a moment as one private-use character, so that
//! escaping and the `%%` codes never cut into it.

use std::ops::Range;

use crate::block::{FieldContext, FieldText, FieldUpdate, MAX_FIELDS_PER_TEXT};
use crate::mtext::{self, marker, marker_index, MARKER_PREFIX as PREFIX, MARKER_SUFFIX as SUFFIX};
use crate::text;
use crate::{Document, SingleLineText};

/// The first of the characters a marker stands as (plane 15, private use).
const HOLDER: u32 = 0xF_0000;

/// The markers in `contents`: their byte ranges and the index each names.
pub(crate) fn marker_spans(contents: &str) -> Vec<(Range<usize>, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = contents.get(from..).and_then(|rest| rest.find(PREFIX)) {
        let start = from + found;
        let end = contents[start..]
            .find(SUFFIX)
            .map(|e| start + e + SUFFIX.len());
        match end.and_then(|end| marker_index(&contents[start..end]).map(|i| (end, i))) {
            Some((end, index)) => {
                out.push((start..end, index));
                from = end;
            }
            None => from = start + PREFIX.len(),
        }
    }
    out
}

fn holder(index: usize) -> char {
    char::from_u32(HOLDER + index as u32).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn held(c: char) -> Option<usize> {
    (c as u32)
        .checked_sub(HOLDER)
        .map(|n| n as usize)
        .filter(|n| *n < MAX_FIELDS_PER_TEXT)
}

/// `contents` with each marker for a field below `count` as one character.
fn hold(contents: &str, count: usize) -> String {
    let mut out = contents.to_owned();
    for (range, index) in marker_spans(contents).into_iter().rev() {
        if index < count {
            out.replace_range(range, &holder(index).to_string());
        }
    }
    out
}

/// The markers back in place of the characters that stood for them.
fn restore(contents: &str) -> String {
    let mut out = String::with_capacity(contents.len());
    for c in contents.chars() {
        match held(c) {
            Some(index) => out.push_str(&marker(index)),
            None => out.push(c),
        }
    }
    out
}

impl SingleLineText {
    /// [`text::percent_codes`] (symbols only) on words that may hold
    /// markers: a `%%` code typed just after a field does not eat into it.
    pub fn percent_codes(contents: &str) -> String {
        restore(&text::percent_codes(
            &hold(contents, MAX_FIELDS_PER_TEXT),
            false,
        ))
    }

    /// What each field shows, by index.
    pub fn field_values(&self) -> Vec<String> {
        mtext::values(&self.fields)
    }

    /// Whether the text holds any field.
    pub fn has_fields(&self) -> bool {
        !self.fields.is_empty()
    }

    /// The fields as one text, for the checks and operations that work on
    /// whole texts.
    pub fn fields_as_text(&self) -> FieldText {
        mtext::as_text(&self.fields)
    }

    /// The fields replaced by those of `text` (as [`Self::fields_as_text`]
    /// gives them, possibly changed).
    pub(crate) fn set_fields_from(&mut self, text: FieldText) {
        if let Some(fields) = mtext::from_text(text) {
            self.fields = fields;
        }
    }

    /// The text with every field brought up to date. An Align or Fit text
    /// whose fields now show other words is fitted again between its points.
    pub fn evaluated(&self, doc: &Document, context: &FieldContext) -> SingleLineText {
        let mut text = self.clone();
        text.fields = mtext::evaluated(&self.fields, doc, context);
        let shown_changed = text.field_values() != self.field_values();
        if let (Some(alignment), Some(style), true) =
            (text.alignment, doc.text_style(text.style()), shown_changed)
        {
            let mut refitted = text.clone();
            if refitted
                .resolve_alignment(alignment.mode, alignment.second, style)
                .is_ok()
            {
                text = refitted;
            }
        }
        text
    }

    /// The words with each marker replaced by what its field shows, for
    /// files that have no data fields.
    pub fn flattened_contents(&self) -> String {
        let mut contents = self.contents.clone();
        for (range, index) in marker_spans(&self.contents).into_iter().rev() {
            if let Some(field) = self.fields.get(index) {
                contents.replace_range(range, &field.display());
            }
        }
        contents
    }

    /// The words handed to the text engine: markers stand as one character
    /// each (see the module notes).
    pub(crate) fn held_contents(&self) -> String {
        hold(&self.contents, self.fields.len())
    }

    /// Projected contents with the markers written out again.
    pub(crate) fn restored(contents: &str) -> String {
        restore(contents)
    }

    /// The character a field marker of an edited projection stands as while
    /// its words are taken back (see [`Self::contents_of_projection`]).
    pub(crate) fn field_holder(span: &str) -> Option<char> {
        marker_index(span).map(holder)
    }

    /// The fields' part of [`Self::validate`].
    pub(crate) fn validate_fields(&self) -> Result<(), &'static str> {
        self.fields_as_text()
            .validate()
            .map_err(|_| "a data field of the text is not valid")
    }

    /// Count what an update of this text did, into `update`.
    pub(crate) fn tally(&self, after: &SingleLineText, update: &mut FieldUpdate) {
        mtext::tally_fields(&self.fields, &after.fields, update);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{DataField, FieldStatus, FieldValue};
    use crate::{Point, TextStyleId};

    fn shown(v: &str) -> DataField {
        DataField::new("AcVar", "x", Some(FieldValue::Text(v.into())))
    }

    fn with_field(contents: &str, value: &str) -> SingleLineText {
        let mut t = SingleLineText::new(Point::default(), 2.5, contents, TextStyleId::STANDARD);
        t.fields = vec![shown(value)];
        t
    }

    #[test]
    fn markers_are_found_by_their_spelling() {
        let contents = format!("a{}b %<\\_FldIdx x>% {}", marker(0), marker(3));
        let spans = marker_spans(&contents);
        assert_eq!(spans.len(), 2, "the broken marker is words");
        assert_eq!(&contents[spans[0].0.clone()], marker(0));
        assert_eq!(spans[1].1, 3);
    }

    #[test]
    fn the_projection_shows_the_value_and_keeps_escapes_and_codes_apart() {
        let t = with_field(&format!(r"A\{}%%u{{b}}", marker(0)), "C:\\x");
        let projected = t.projection();
        assert_eq!(projected.fields, t.fields);
        assert_eq!(
            projected.contents,
            format!(r"A\\{}\L\{{b\}}\l", marker(0)),
            "the marker is neither escaped nor cut by the code after it"
        );
    }

    #[test]
    fn the_field_is_drawn_as_its_value() {
        let style = crate::TextStyle::standard();
        let t = with_field(&format!("A{}", marker(0)), "BCD");
        let typed = SingleLineText::new(Point::default(), 2.5, "ABCD", TextStyleId::STANDARD);
        let width = |t: &SingleLineText| t.projection().layout(&style).actual_width;
        assert!((width(&t) - width(&typed)).abs() < 1e-9);
    }

    #[test]
    fn the_words_come_back_from_an_edited_projection_with_their_markers() {
        let t = with_field(&format!("Date: {}%%u!%%u", marker(0)), "x");
        let back = SingleLineText::contents_of_projection(&t.projection().contents);
        assert_eq!(back, t.contents);
    }

    #[test]
    fn a_marker_for_no_field_is_not_drawn() {
        let style = crate::TextStyle::standard();
        let mut t = with_field(&format!("A{}", marker(3)), "x");
        t.fields.clear();
        let plain = SingleLineText::new(Point::default(), 2.5, "A", TextStyleId::STANDARD);
        let width = |t: &SingleLineText| t.projection().layout(&style).actual_width;
        assert!((width(&t) - width(&plain)).abs() < 1e-9);
    }

    #[test]
    fn percent_codes_do_not_eat_into_a_marker() {
        let typed = format!("{}%%d", marker(0));
        assert_eq!(
            SingleLineText::percent_codes(&typed),
            format!("{}\u{B0}", marker(0))
        );
    }

    #[test]
    fn flattening_writes_the_values() {
        let t = with_field(&format!("File {} ok {}", marker(0), marker(4)), "plan");
        assert_eq!(
            t.flattened_contents(),
            format!("File plan ok {}", marker(4))
        );
    }

    #[test]
    fn evaluating_updates_the_fields_and_leaves_the_words() {
        let mut t = with_field(&format!("File {}", marker(0)), "old");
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

    #[test]
    fn a_fitted_text_is_fitted_again_to_its_new_value() {
        let doc = Document::default();
        let style = doc.text_style(TextStyleId::STANDARD).cloned().unwrap();
        let mut t = with_field(&format!("File {}", marker(0)), "a");
        t.fields = vec![DataField::file_name()];
        t.resolve_alignment(crate::TextAlignmentMode::Fit, Point::new(20.0, 0.0), &style)
            .unwrap();
        let ctx = FieldContext {
            file_name: Some("a much longer name.lcad".into()),
            ..FieldContext::default()
        };
        let after = t.evaluated(&doc, &ctx);
        let width = after.projection().layout(&style).actual_width;
        assert!((width - 20.0).abs() < 1e-8, "{width}");
        assert!(after.placement.width_factor < t.placement.width_factor);
    }
}
