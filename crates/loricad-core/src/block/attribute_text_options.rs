//! One attribute's text settings as the Attribute Editor's Text Options tab
//! edits them.

use std::f64::consts::PI;

use super::attribute::AttributeText;
use super::attribute_draft::Justification;
use super::AttributeLines;
use crate::TextStyleId;

/// One attribute's text settings in the Attribute Editor.
#[derive(Clone, Debug, PartialEq)]
pub struct TextOptions {
    pub style: TextStyleId,
    pub justification: Justification,
    pub backwards: bool,
    pub upside_down: bool,
    pub height: f64,
    pub width_factor: f64,
    /// Degrees.
    pub rotation: f64,
    /// Degrees.
    pub oblique: f64,
    /// Where a multiline attribute wraps (0 for no wrapping); `None` for a
    /// single line.
    pub boundary_width: Option<f64>,
}

impl TextOptions {
    pub(super) fn of(t: &AttributeText) -> Self {
        Self {
            style: t.style,
            justification: Justification::from_parts(t.horizontal, t.vertical),
            backwards: t.generation_flags & 2 != 0,
            upside_down: t.generation_flags & 4 != 0,
            height: t.height,
            width_factor: t.width_factor,
            rotation: t.rotation.to_degrees(),
            oblique: t.oblique.to_degrees(),
            boundary_width: t.lines.map(|lines| lines.width),
        }
    }

    pub(super) fn write(&self, t: &mut AttributeText) {
        let (horizontal, vertical) = self.justification.parts();
        t.style = self.style;
        t.horizontal = horizontal;
        t.vertical = vertical;
        t.generation_flags = (t.generation_flags & !6)
            | if self.backwards { 2 } else { 0 }
            | if self.upside_down { 4 } else { 0 };
        t.height = self.height;
        t.width_factor = self.width_factor;
        t.rotation = crate::arc::normalize(self.rotation.to_radians());
        t.oblique = (self.oblique.to_radians()).clamp(-PI / 2.0 + 1e-6, PI / 2.0 - 1e-6);
        t.lines = self.boundary_width.map(|width| AttributeLines { width });
    }
}
