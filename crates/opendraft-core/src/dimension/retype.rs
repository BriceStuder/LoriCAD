//! Typing over a dimension's words in place (TEXTEDIT, double-click), in
//! the multiline text editor, as AutoCAD does. The words are multiline text
//! contents (line breaks, bold, colours); the editor shows the measurement
//! written out where `<>` stands, and what comes back keeps the measurement
//! live wherever it is still written out in full, as AutoCAD's measurement
//! field does.

use super::{DimText, Dimension};
use crate::mtext::{marker_index, MTextAttachment};
use crate::text::escape_for_contents;
use crate::{Entity, MText};

impl Dimension {
    /// The contents the editor starts from: the typed text with the
    /// measurement in place of its `<>`, the measurement alone, or nothing
    /// when the text is hidden. AutoCAD's `\X` shows as typed, so it can be
    /// seen and changed.
    pub fn editable_text(&self) -> String {
        let measured = escape_for_contents(&self.measured_label());
        match &self.text {
            DimText::Measured => measured,
            DimText::Hidden => String::new(),
            DimText::Custom(typed) => x_as_typed(&typed.replacen("<>", &measured, 1)),
        }
    }

    /// The text for the editor's `edited` text, opened on
    /// [`Self::editable_text`]: the measurement alone (or `<>`) is the
    /// measurement again; the measurement written out inside other words
    /// becomes `<>`, so it still follows the geometry; anything else is
    /// fixed text. A field is kept as the words it shows, and `\X` typed in
    /// the words is AutoCAD's `\X`, as in AutoCAD's editor.
    pub fn retyped_text(&self, edited: &MText) -> DimText {
        let typed = x_from_typed(&baked(edited));
        let typed = typed.trim_end_matches("\\P");
        let measured = escape_for_contents(&self.measured_label());
        if typed == measured || typed == "<>" || typed.is_empty() {
            return DimText::Measured;
        }
        if !measured.is_empty() && !typed.contains("<>") && typed.contains(measured.as_str()) {
            return DimText::Custom(typed.replacen(measured.as_str(), "<>", 1));
        }
        DimText::Custom(typed.to_owned())
    }

    /// The words `contents` (format codes, as an editor holds them) as one
    /// text centred where the dimension's words are drawn, at their height,
    /// angle and text style: what the in-place editor opens on. `None` when
    /// the dimension draws nothing.
    pub fn text_in_place(&self, contents: &str) -> Option<MText> {
        let built = self.build()?;
        let label = match first_label(&built.pieces) {
            Some(label) => label,
            // Hidden words: place the measurement to borrow its height and
            // angle.
            None => {
                let mut shown = self.clone();
                shown.text = DimText::Measured;
                first_label(&shown.build()?.pieces)?
            }
        };
        let mut text = MText::new(
            built.text_centre,
            label.nominal_height,
            contents,
            label.style,
        );
        text.direction = label.direction;
        text.attachment = MTextAttachment::MiddleCenter;
        Some(text)
    }
}

/// `text`'s contents with each field marker replaced by the words the field
/// shows: a dimension keeps no fields of its own.
fn baked(text: &MText) -> String {
    let values = text.field_values();
    let mut contents = text.contents.clone();
    for span in text.field_spans().into_iter().rev() {
        let shown = contents
            .get(span.clone())
            .and_then(marker_index)
            .and_then(|i| values.get(i))
            .map(|value| escape_for_contents(value))
            .unwrap_or_default();
        contents.replace_range(span, &shown);
    }
    contents
}

/// `contents` with AutoCAD's `\X` code written as the editor holds a typed
/// backslash and X (`\\X`), so the editor shows it.
fn x_as_typed(contents: &str) -> String {
    let mut out = String::with_capacity(contents.len() + 2);
    let mut chars = contents.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('X') => out.push_str("\\\\X"),
            Some(next) => {
                out.push('\\');
                out.push(next);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// `contents` with each typed backslash and X (`\\X`) turned back into
/// AutoCAD's `\X` code.
fn x_from_typed(contents: &str) -> String {
    let mut out = String::with_capacity(contents.len());
    let mut chars = contents.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') if chars.peek() == Some(&'X') => {
                chars.next();
                out.push_str("\\X");
            }
            Some(next) => {
                out.push('\\');
                out.push(next);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The first of a dimension's pieces that is words.
fn first_label(pieces: &[Entity]) -> Option<MText> {
    pieces.iter().find_map(|piece| match piece {
        Entity::MText(text) => Some((**text).clone()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DimStyle, Point};

    fn twenty() -> Dimension {
        Dimension::aligned(
            Point::new(0.0, 0.0),
            Point::new(20.0, 0.0),
            Point::new(0.0, 8.0),
            &DimStyle::default(),
        )
    }

    #[test]
    fn the_editor_shows_the_measurement_written_out() {
        let mut d = twenty();
        assert_eq!(d.editable_text(), "20.00");
        d.text = DimText::Custom("%%c<> TYP".into());
        assert_eq!(d.editable_text(), "%%c20.00 TYP");
        d.text = DimText::Hidden;
        assert_eq!(d.editable_text(), "");
    }

    fn typed(d: &Dimension, contents: &str) -> DimText {
        let mut edited = d.text_in_place("").unwrap();
        edited.contents = contents.to_owned();
        d.retyped_text(&edited)
    }

    #[test]
    fn the_measurement_kept_in_the_words_stays_live() {
        let d = twenty();
        assert_eq!(
            typed(&d, "2x 20.00 TYP"),
            DimText::Custom("2x <> TYP".into())
        );
        assert_eq!(typed(&d, "20.00"), DimText::Measured);
        assert_eq!(typed(&d, "<>"), DimText::Measured);
        assert_eq!(typed(&d, "<> H7"), DimText::Custom("<> H7".into()));
        assert_eq!(
            typed(&d, "{\\L20.00}\\PSEE NOTE"),
            DimText::Custom("{\\L<>}\\PSEE NOTE".into()),
            "formatting and line breaks are kept"
        );
    }

    #[test]
    fn other_words_are_fixed_text() {
        let d = twenty();
        assert_eq!(typed(&d, "20.50"), DimText::Custom("20.50".into()));
        assert_eq!(typed(&d, "SEE NOTE"), DimText::Custom("SEE NOTE".into()));
        assert_eq!(
            typed(&d, "20.00\\P"),
            DimText::Measured,
            "a last empty line"
        );
    }

    /// The editor holds a typed backslash as `\\`: typed `\X` is AutoCAD's
    /// `\X`, and a `\X` already there shows as typed.
    #[test]
    fn x_typed_in_the_editor_splits_the_words() {
        let mut d = twenty();
        assert_eq!(
            typed(&d, "20.00\\\\Xtest"),
            DimText::Custom("<>\\Xtest".into())
        );
        assert_eq!(
            typed(&d, "a\\\\\\\\Xb"),
            DimText::Custom("a\\\\\\Xb".into()),
            "a backslash typed before \\X stays one"
        );
        d.text = DimText::Custom("<>\\Xtest".into());
        assert_eq!(d.editable_text(), "20.00\\\\Xtest");
        let mut same = d.text_in_place(&d.editable_text()).unwrap();
        same.contents = d.editable_text();
        assert_eq!(d.retyped_text(&same), d.text, "unchanged words stay");
    }

    #[test]
    fn a_field_is_kept_as_the_words_it_shows() {
        let d = twenty();
        let mut edited = d.text_in_place("<> ").unwrap();
        let at = edited.contents.len();
        let shown = Some(crate::block::FieldValue::Text("A{1}".into()));
        let field = crate::block::DataField::new("AcVar", "x", shown);
        assert!(edited.insert_field(at, field).is_some());
        assert_eq!(
            d.retyped_text(&edited),
            DimText::Custom("<> A\\{1\\}".into())
        );
    }

    #[test]
    fn several_lines_are_drawn_and_stand_taller() {
        let mut d = twenty();
        d.text = DimText::Custom("<>\\PSEE NOTE".into());
        assert_eq!(d.label(), "20.00\nSEE NOTE");
        let words: Vec<_> = d
            .picture()
            .into_iter()
            .filter_map(|piece| match piece {
                Entity::MText(t) => Some(t.contents),
                _ => None,
            })
            .collect();
        assert_eq!(words, ["20.00\\PSEE NOTE"]);
        let one = super::super::font::contents_height("20.00", 2.5);
        let two = super::super::font::contents_height("20.00\\PSEE NOTE", 2.5);
        assert!((one - 2.5).abs() < 1e-9 && two > 1.5 * one);
    }

    #[test]
    fn the_editor_opens_where_the_words_are_drawn() {
        let mut d = twenty();
        let centre = d.text_centre().unwrap();
        let text = d.text_in_place("20.00").unwrap();
        assert_eq!(text.insertion, centre);
        assert_eq!(text.attachment, MTextAttachment::MiddleCenter);
        assert!((text.nominal_height - d.style.text_height).abs() < 1e-9);
        d.text = DimText::Hidden;
        assert!(
            d.text_in_place("").is_some(),
            "hidden words still have a place"
        );
    }
}
