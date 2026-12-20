//! Lengths on the paper as the dialogs show and take them: in the setup's
//! paper unit. The draft keeps every one of them in millimetres.

use eframe::egui;
use loricad_core::{InsertUnits, PaperUnits, PlotSettings};
use loricad_ui::widgets;

use crate::app::unit_status::short_label;

pub(in crate::app) struct PaperUnit {
    mm: f64,
    /// "mm", or "in" in the interface language.
    pub name: String,
}

impl PaperUnit {
    pub fn of(plot: &PlotSettings) -> PaperUnit {
        let inches = plot.paper_units == PaperUnits::Inches;
        let unit = InsertUnits::from_code(if inches { 1 } else { 4 });
        PaperUnit {
            mm: plot.paper_unit_mm(),
            name: unit.map(short_label).unwrap_or_default(),
        }
    }

    fn inches(&self) -> bool {
        self.mm != 1.0
    }

    /// A length in mm as text: whole `decimals` of a millimetre, or
    /// hundredths of an inch.
    pub fn text(&self, length_mm: f64, decimals: usize) -> String {
        if !self.inches() {
            return format!("{length_mm:.decimals$}");
        }
        let text = format!("{:.2}", length_mm / self.mm);
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }

    /// The size of a sheet: "297 × 210 mm", "11 × 8.5 in".
    pub fn size_text(&self, width_mm: f64, height_mm: f64) -> String {
        let (width, height) = (self.text(width_mm, 0), self.text(height_mm, 0));
        format!("{width} × {height} {}", self.name)
    }

    /// What a field shows for a length in mm: thousandths of an inch are
    /// finer than any plotter.
    fn shown(&self, length_mm: f64) -> f64 {
        if !self.inches() {
            return length_mm;
        }
        (length_mm / self.mm * 1000.0).round() / 1000.0
    }

    /// A number field for a length kept in mm, the unit after it if `named`.
    /// The length is written only when the field is changed, so showing it
    /// in inches never rounds it. `speed` is in mm.
    pub fn field(
        &self,
        ui: &mut egui::Ui,
        theme: &loricad_ui::Theme,
        length_mm: &mut f64,
        named: bool,
        speed: f64,
        width: f32,
    ) {
        let before = self.shown(*length_mm);
        let mut value = before;
        let name = if named { self.name.as_str() } else { "" };
        let speed = if self.inches() { speed / 10.0 } else { speed };
        widgets::number_field_width(ui, theme, &mut value, name, speed, width);
        if value != before {
            *length_mm = value * self.mm;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_reads_in_the_unit_of_its_setup() {
        let mut plot = PlotSettings::for_layout(279.4, 215.9);
        let unit = PaperUnit::of(&plot);
        assert_eq!(unit.size_text(279.4, 215.9), "279 × 216 mm");
        assert_eq!(unit.text(5.81, 1), "5.8");
        plot.paper_units = PaperUnits::Inches;
        let unit = PaperUnit::of(&plot);
        assert_eq!(unit.size_text(279.4, 215.9), "11 × 8.5 in");
        assert_eq!(unit.text(5.81, 1), "0.23");
        assert_eq!(unit.shown(-2569.84), -101.175);
    }

    #[test]
    fn showing_a_length_in_inches_does_not_round_it() {
        let mut plot = PlotSettings::for_layout(297.0, 210.0);
        plot.paper_units = PaperUnits::Inches;
        let unit = PaperUnit::of(&plot);
        let (ctx, theme) = (egui::Context::default(), loricad_ui::Theme::default());
        let mut length = 5.81;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            unit.field(ui, &theme, &mut length, true, 0.1, 74.0);
        });
        // Nothing paints here, so the font picture is not uploaded.
        out.textures_delta.clear();
        assert_eq!(length, 5.81);
    }
}
