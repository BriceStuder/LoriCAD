//! Typing over a dimension's words in place (TEXTEDIT, double-click). The
//! editor shows the words as drawn, the measurement written out where `<>`
//! stands; what comes back keeps the measurement live wherever it is still
//! written out in full, as AutoCAD's measurement field does.

use super::{DimText, Dimension};
use crate::mtext::MTextAttachment;
use crate::{Entity, MText};

impl Dimension {
    /// The words the editor starts from: the typed text with the
    /// measurement in place of its `<>`, the measurement alone, or nothing
    /// when the text is hidden.
    pub fn editable_text(&self) -> String {
        let measured = self.measured_label();
        match &self.text {
            DimText::Measured => measured,
            DimText::Hidden => String::new(),
            DimText::Custom(typed) => typed.replacen("<>", &measured, 1),
        }
    }

    /// The text for words `typed` over [`Self::editable_text`]: the
    /// measurement alone (or `<>`) is the measurement again; the
    /// measurement written out inside other words becomes `<>`, so it
    /// still follows the geometry; anything else is fixed text.
    pub fn retyped_text(&self, typed: &str) -> DimText {
        let measured = self.measured_label();
        let typed = typed.trim_end_matches(['\r', '\n']);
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

    #[test]
    fn the_measurement_kept_in_the_words_stays_live() {
        let d = twenty();
        assert_eq!(
            d.retyped_text("2x 20.00 TYP"),
            DimText::Custom("2x <> TYP".into())
        );
        assert_eq!(d.retyped_text("20.00"), DimText::Measured);
        assert_eq!(d.retyped_text("<>"), DimText::Measured);
        assert_eq!(d.retyped_text("<> H7"), DimText::Custom("<> H7".into()));
    }

    #[test]
    fn other_words_are_fixed_text() {
        let d = twenty();
        assert_eq!(d.retyped_text("20.50"), DimText::Custom("20.50".into()));
        assert_eq!(
            d.retyped_text("SEE NOTE"),
            DimText::Custom("SEE NOTE".into())
        );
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
