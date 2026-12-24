//! The scale of a viewport as it reads on the paper: 1:25 means that 25 mm of
//! the real thing are 1 mm of the printed sheet, whatever unit the drawing is
//! in. [`Viewport::scale`] is sheet units per model unit, so in a drawing in
//! metres a 1:25 viewport has a `scale` of 40 (1000 / 25). What joins the two
//! is the sheet's [`Layout::real_size`]: the `scale` of a 1:1 viewport.

use super::{format_scale, parse_scale, tidy_scale, Layout, Viewport};
use crate::{Document, InsertUnits, LayoutId};

impl Layout {
    /// The [`Viewport::scale`] that shows a model in `units` at its real size
    /// on the printed sheet. A drawing without a unit is taken to be in the
    /// sheet's own (a unit is a millimetre of paper).
    pub fn real_size(&self, units: InsertUnits) -> f64 {
        // The paper is in millimetres, but for AutoCAD's layouts in inches.
        let paper_mm = self.plot.paper_unit_mm();
        let model_mm = units.metres().map_or(paper_mm, |m| m * 1000.0);
        // A sheet drawn to be plotted at another scale than 1:1.
        let plotted = self.plot.scale.ratio().unwrap_or(1.0);
        let size = model_mm / (paper_mm * plotted);
        if size.is_finite() && size > 0.0 {
            size
        } else {
            1.0
        }
    }
}

impl Document {
    /// The [`Viewport::scale`] of a 1:1 viewport on `layout`, from the units
    /// of the drawing and of the sheet; a viewport's scale divided by it is
    /// the one to show.
    pub fn viewport_real_size(&self, layout: LayoutId) -> f64 {
        self.layout(layout)
            .map_or(1.0, |l| l.real_size(self.units().insert))
    }

    /// The millimetres in a unit of the sheets' paper: that of the first
    /// layout, as a drawing's sheets share theirs.
    pub fn sheet_unit_mm(&self) -> f64 {
        self.layouts()
            .first()
            .map_or(1.0, |l| l.plot.paper_unit_mm())
    }

    /// The scale, as it reads on paper, at which `paper_unit` drawing units
    /// make one unit of paper (see
    /// [`annotation_scale`](crate::Attributes::annotation_scale)): 0.02 for 50 in a drawing in
    /// millimetres, or 0.05 in metres.
    pub fn paper_scale(&self, paper_unit: f64) -> f64 {
        let paper_mm = self.sheet_unit_mm();
        let model_mm = self
            .units()
            .insert
            .metres()
            .map_or(paper_mm, |m| m * 1000.0);
        paper_mm / (paper_unit * model_mm)
    }
}

/// Read a scale as typed: a ratio (`1:50`, `2:1`, `1/50`), or a number alone,
/// which is the factor itself (`50` is 50:1, `0.02` is 1:50). A decimal comma
/// will do.
pub fn read_scale(text: &str) -> Option<f64> {
    parse_scale(&text.replace(',', "."))
}

/// A scale as a ratio to show: `1:50`, `2:1`, `1:37.5`; to three decimals.
pub fn scale_label(scale: f64) -> String {
    let short = |n: f64| {
        let text = format!("{n:.3}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    let exact = format_scale(scale);
    if exact.contains(':') {
        exact
    } else if scale < 1.0 {
        format!("1:{}", short(1.0 / scale))
    } else {
        format!("{}:1", short(scale))
    }
}

/// Whether two scales are the same but for rounding.
pub fn same_scale(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

/// The largest of `scales` at which what just fits at `fit` is all seen; a
/// tidy scale when none of them is small enough.
pub fn fitting_scale(scales: &[f64], fit: f64) -> f64 {
    scales
        .iter()
        .copied()
        .filter(|s| *s <= fit || same_scale(*s, fit))
        .max_by(f64::total_cmp)
        .unwrap_or_else(|| tidy_scale(fit))
}

impl Viewport {
    /// The same window framing `model` at one of `scales` (as they read on
    /// paper), `real_size` being the sheet's [`Layout::real_size`]. With
    /// nothing to frame the view is kept.
    pub fn at_listed_scale(
        self,
        model: Option<crate::Bounds>,
        scales: &[f64],
        real_size: f64,
    ) -> Self {
        let fit = model.and_then(|b| self.fit_of(b));
        Viewport {
            scale: fit.map_or(self.scale, |fit| {
                fitting_scale(scales, fit / real_size) * real_size
            }),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bounds, PaperUnits, PlotScale, PlotSettings, Point, StandardScale};

    fn layout() -> Layout {
        Layout {
            id: LayoutId(1),
            name: "A4".into(),
            width: 297.0,
            height: 210.0,
            plot: PlotSettings::for_layout(297.0, 210.0),
            paper_frozen: Vec::new(),
        }
    }

    fn units(code: i64) -> InsertUnits {
        InsertUnits::from_code(code).unwrap()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * b.abs()
    }

    #[test]
    fn a_1_to_25_viewport_takes_the_drawing_s_unit_into_account() {
        let sheet = layout();
        let scale = |code| sheet.real_size(units(code)) / 25.0;
        assert!(close(scale(6), 40.0), "metres: 1000 / 25");
        assert!(close(scale(5), 0.4), "centimetres: 10 / 25");
        assert!(close(scale(4), 0.04), "millimetres");
        assert!(close(scale(1), 25.4 / 25.0), "inches");
        assert!(close(scale(0), 0.04), "no unit: a unit is a millimetre");
    }

    #[test]
    fn a_sheet_in_inches_or_not_plotted_at_1_to_1_counts_too() {
        let mut sheet = layout();
        sheet.plot.paper_units = PaperUnits::Inches;
        assert!(close(sheet.real_size(units(1)), 1.0), "inch on inch");
        assert!(close(sheet.real_size(units(0)), 1.0), "no unit");
        assert!(close(sheet.real_size(units(4)), 1.0 / 25.4));
        // A sheet drawn in metres, plotted 1000 mm to a unit.
        let mut sheet = layout();
        sheet.plot.scale = PlotScale::Custom {
            paper_units: 1000.0,
            drawing_units: 1.0,
        };
        assert!(close(sheet.real_size(units(6)), 1.0), "metre on metre");
        sheet.plot.scale = PlotScale::Standard {
            kind: StandardScale::Fit,
            value: 0.3,
        };
        assert!(close(sheet.real_size(units(4)), 1.0), "a fit says nothing");
    }

    #[test]
    fn scales_are_typed_as_ratios_or_as_the_factor_itself() {
        for (text, want) in [
            ("1:50", 0.02),
            ("2:1", 2.0),
            ("1/100", 0.01),
            ("50", 50.0),
            ("0.02", 0.02),
            ("1", 1.0),
            (" 1:37,5 ", 1.0 / 37.5),
        ] {
            assert!(close(read_scale(text).unwrap(), want), "{text}");
        }
        for bad in ["", "abc", "0", "-50", "1:0", "1:"] {
            assert_eq!(read_scale(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn scales_are_shown_as_ratios_however_odd() {
        for (scale, text) in [
            (0.02, "1:50"),
            (1.0, "1:1"),
            (4.0, "4:1"),
            (1.0 / 37.5, "1:37.5"),
            (2.5, "2.5:1"),
            (0.3, "1:3.333"),
        ] {
            assert_eq!(scale_label(scale), text);
        }
        assert_eq!(scale_label(40.0 / 1000.0), "1:25", "in metres");
    }

    #[test]
    fn a_new_viewport_takes_the_largest_listed_scale_that_shows_it_all() {
        let list = [1.0, 0.1, 0.05, 0.02, 0.01];
        assert_eq!(fitting_scale(&list, 0.04), 0.02);
        assert_eq!(fitting_scale(&list, 0.05), 0.05);
        assert_eq!(fitting_scale(&list, 0.003), 0.0025, "none: a tidy one");
        // A 10 x 6 m house in metres, on an A4 sheet.
        let house = Bounds::from_points(Point::new(0.0, 0.0), Point::new(10.0, 6.0));
        let vp = Viewport::framing(Point::new(150.0, 100.0), 280.0, 190.0, Some(house));
        let vp = vp.at_listed_scale(Some(house), &list, 1000.0);
        assert!(close(vp.scale, 20.0), "1:50, got {}", vp.scale);
        assert_eq!(vp.view_center, Point::new(5.0, 3.0));
        let empty = Viewport::framing(Point::new(0.0, 0.0), 10.0, 10.0, None);
        assert_eq!(
            empty.clone().at_listed_scale(None, &list, 1000.0),
            empty,
            "nothing drawn"
        );
    }
}
