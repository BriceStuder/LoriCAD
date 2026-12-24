//! The size an annotation takes from the scale zone it is begun in: the
//! commands type and remember sizes as they are on paper there. Which zone it
//! is, and whether the drawing wants it, is `Document::annotation_zone`; it
//! is asked only while the zones are shown, so nothing is sized unseen.

use loricad_commands::{Cancelled, Editor, Wording};
use loricad_core::layout::scale_label;
use loricad_core::mleader::MLeaderStyle;
use loricad_core::{DimStyle, Point};
use loricad_ui::key;

use crate::defaults::EditorDefaults;

/// What sizes an annotation: the zone it was begun in, or nothing.
#[derive(Clone, Debug, Default)]
pub(crate) struct Paper {
    /// How many drawing units make one unit of paper; `None` outside a zone.
    pub unit: Option<f64>,
    /// The zone's scale as it reads: `1:50`.
    pub scale: String,
}

impl Paper {
    /// What sizes an annotation begun at `at`. A zone is named on the command
    /// line, as it changes what the sizes mean.
    pub fn at(ed: &Editor, at: Point) -> Result<Self, Cancelled> {
        if !ed.defaults().zones_shown.get() {
            return Ok(Self::default());
        }
        let Some(zone) = ed.read(move |doc| doc.annotation_zone(at))? else {
            return Ok(Self::default());
        };
        ed.say(Wording::new(
            key!("Scale zone: %{zone}"),
            &[("zone", &zone.label())],
        ));
        Ok(Self {
            unit: Some(zone.paper_unit),
            scale: scale_label(zone.scale),
        })
    }

    /// What a size on paper is multiplied by: 1 outside a zone.
    pub fn factor(&self) -> f64 {
        self.unit.unwrap_or(1.0)
    }

    /// The current dimension style, at the zone's scale instead of its own.
    pub fn dim_style(&self, ed: &Editor) -> Result<DimStyle, Cancelled> {
        let style = ed.read(|doc| doc.dim_style().clone())?;
        Ok(style.at_scale(self.unit))
    }

    /// The current multileader style, at the zone's scale instead of its own.
    pub fn mleader_style(&self, ed: &Editor) -> Result<MLeaderStyle, Cancelled> {
        let style = ed.read(|doc| {
            doc.mleader_style(doc.current_mleader_style())
                .cloned()
                .unwrap_or_else(MLeaderStyle::standard)
        })?;
        Ok(style.at_scale(self.unit))
    }
}

#[cfg(test)]
#[path = "zone_size_tests.rs"]
mod tests;
