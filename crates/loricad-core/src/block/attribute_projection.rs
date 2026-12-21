//! How attribute text is drawn: as multiline text in the block's
//! coordinates, placed by its justification.

use crate::block::attribute::{AttributeText, TextHorizontal, TextVertical};
use crate::block::attribute_lines::shown_contents;
use crate::block::field::FieldText;
use crate::mtext::{MText, MTextAttachment, TextMirror};
use crate::text::escape_for_contents;
use crate::Point;

impl AttributeText {
    fn attachment(&self) -> MTextAttachment {
        use MTextAttachment::*;
        let vertical = match (self.vertical, self.lines) {
            // Multiline text has no baseline: AutoCAD hangs it below its
            // point.
            (TextVertical::Baseline, Some(_)) => TextVertical::Top,
            (vertical, _) => vertical,
        };
        match (vertical, self.horizontal) {
            (TextVertical::Top, TextHorizontal::Left) => TopLeft,
            (TextVertical::Top, TextHorizontal::Center) => TopCenter,
            (TextVertical::Top, TextHorizontal::Right) => TopRight,
            (TextVertical::Middle, TextHorizontal::Left) => MiddleLeft,
            (TextVertical::Middle, TextHorizontal::Center) => MiddleCenter,
            (TextVertical::Middle, TextHorizontal::Right) => MiddleRight,
            (_, TextHorizontal::Left) => BottomLeft,
            (_, TextHorizontal::Center) => BottomCenter,
            (_, TextHorizontal::Right) => BottomRight,
        }
    }

    /// The plain `text` (a tag) as multiline text in the block's
    /// coordinates, which is how it is drawn, picked and measured. A
    /// baseline-justified line is drawn from its bottom edge.
    pub fn projection(&self, text: &str) -> MText {
        self.projection_of_contents(&escape_for_contents(text))
    }

    /// `value` as it is drawn: plain text on one line, or the contents of a
    /// multiline attribute.
    pub fn value_projection(&self, value: &FieldText) -> MText {
        match self.lines {
            Some(_) => self.projection_of_contents(&shown_contents(value)),
            None => self.projection(&value.display()),
        }
    }

    fn projection_of_contents(&self, text: &str) -> MText {
        let mut contents = String::new();
        if (self.width_factor - 1.0).abs() > 1e-9 {
            contents.push_str(&format!("\\W{};", self.width_factor));
        }
        if self.oblique.abs() > 1e-9 {
            contents.push_str(&format!("\\Q{};", self.oblique.to_degrees()));
        }
        contents.push_str(text);
        let mut m = MText::new(self.position, self.height, contents, self.style);
        m.reference_width = self.lines.map_or(0.0, |lines| lines.width);
        m.direction = Point::new(self.rotation.cos(), self.rotation.sin());
        m.attachment = self.attachment();
        m.mirror = TextMirror {
            backward: self.generation_flags & 2 != 0,
            upside_down: self.generation_flags & 4 != 0,
        };
        m
    }
}
