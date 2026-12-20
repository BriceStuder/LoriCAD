//! The Scale and Offset rows of the Plot box. Fitted or centred, their
//! fields are off and show what Fit and Center come to (`Placed`). With
//! "Layouts always in mm" a layout has no scale to set: it is plotted 1:1,
//! or an area of it is fitted to the paper.

use eframe::egui;
use loricad_core::{plot_settings::flags, PaperUnits, PlotScale, StandardScale};
use loricad_ui::widgets;

use super::{flag_checkbox, has_flag, set_flag, PaperUnit, Placed};
use crate::layouts::PageDraft;
use crate::plot_controls::PlotControlState;
use loricad_ui::i18n::{tr, tr_in};
use loricad_ui::key;
use rust_i18n::t;

/// The rows that say how big the plot is: the paper unit and the scale, or
/// only Fit for a layout that is always in mm (and nothing for its Layout
/// area, plotted 1:1).
pub(super) fn scale_rows(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    controls: &PlotControlState,
    (placed, in_mm): (Option<Placed>, bool),
) {
    if in_mm && !draft.own_scale {
        if controls.can_fit {
            widgets::field_label(ui, theme, &t!("Scale"));
            fit_checkbox(ui, draft);
            ui.end_row();
        } else if is_fit(draft) {
            // The area was fitted and is the whole sheet now.
            set_scale(draft, PlotScale::ONE_TO_ONE);
        }
        return;
    }
    let model = draft.space == loricad_core::plot::PlotSpace::Model;
    if !(in_mm && model) || draft.plot.paper_units == PaperUnits::Inches {
        widgets::field_label(ui, theme, &t!("Paper unit"));
        unit_dropdown(ui, theme, draft);
        ui.end_row();
    }
    widgets::field_label(ui, theme, &t!("Scale"));
    scale_row(ui, theme, draft, controls, placed);
    ui.end_row();
}

fn is_fit(draft: &PageDraft) -> bool {
    draft.plot.scale.ratio().is_none()
}

fn set_scale(draft: &mut PageDraft, scale: PlotScale) {
    let standard = matches!(scale, PlotScale::Standard { .. });
    set_flag(draft, flags::USE_STANDARD_SCALE, standard);
    draft.plot.scale = scale;
}

/// The scale as the two sides of a ratio; what was typed before when fitted.
fn sides(draft: &PageDraft) -> (f64, f64) {
    match draft.plot.scale {
        PlotScale::Custom {
            paper_units,
            drawing_units,
        } => (paper_units, drawing_units),
        scale => match scale.ratio() {
            Some(ratio) if ratio < 1.0 => (1.0, 1.0 / ratio),
            Some(ratio) => (ratio, 1.0),
            None => draft.kept_scale,
        },
    }
}

fn custom((paper_units, drawing_units): (f64, f64)) -> PlotScale {
    if paper_units == drawing_units {
        return PlotScale::ONE_TO_ONE;
    }
    PlotScale::Custom {
        paper_units,
        drawing_units,
    }
}

/// Fit to paper; turned off, the scale there was before comes back.
fn fit_checkbox(ui: &mut egui::Ui, draft: &mut PageDraft) {
    let mut fit = is_fit(draft);
    if !ui.checkbox(&mut fit, t!("Fit")).changed() {
        return;
    }
    if fit {
        draft.kept_scale = sides(draft);
        let kind = StandardScale::Fit;
        set_scale(draft, PlotScale::Standard { kind, value: 1.0 });
    } else {
        set_scale(draft, custom(draft.kept_scale));
    }
}

fn unit_dropdown(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut PageDraft) {
    let name = |unit| match unit {
        PaperUnits::Inches => tr(key!("Inches")),
        _ => tr(key!("Millimeters")),
    };
    let current = name(draft.plot.paper_units);
    widgets::dropdown(ui, theme, "plot_paper_unit", &current, 130.0, |ui| {
        for unit in [PaperUnits::Millimeters, PaperUnits::Inches] {
            ui.selectable_value(&mut draft.plot.paper_units, unit, name(unit));
        }
    });
}

/// Fit to paper, or plotted paper units = drawing units.
fn scale_row(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    controls: &PlotControlState,
    placed: Option<Placed>,
) {
    let unit = PaperUnit::of(&draft.plot).name;
    ui.horizontal(|ui| {
        ui.add_enabled_ui(controls.can_fit, |ui| fit_checkbox(ui, draft));
        ui.add_enabled_ui(controls.can_edit_scale, |ui| {
            // Fitted, the fields show the scale it comes to, 1 mm = n units.
            let fitted = placed.filter(|_| is_fit(draft));
            let before = fitted.map_or(sides(draft), |p| {
                (1.0, draft.plot.paper_unit_mm() / p.scale)
            });
            let (mut paper, mut drawing) = before;
            widgets::number_field_width(ui, theme, &mut paper, &unit, 0.1, 62.0);
            ui.label("=");
            widgets::number_field_width(ui, theme, &mut drawing, &t!("units"), 0.1, 74.0);
            if (paper, drawing) != before && !(is_fit(draft) && controls.can_fit) {
                set_scale(draft, custom((paper, drawing)));
            }
        });
    });
}

/// Centre the plot, or its offset from the printable corner.
pub(super) fn offset_row(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    controls: &PlotControlState,
    placed: Option<Placed>,
) {
    ui.horizontal(|ui| {
        ui.add_enabled_ui(controls.can_center, |ui| {
            flag_checkbox(
                ui,
                draft,
                flags::PLOT_CENTERED,
                &tr_in(key!("plot: Center")),
            );
        })
        .response
        .on_disabled_hover_text(t!("A layout plots from the corner of its printable area."));
        ui.add_enabled_ui(controls.can_edit_offset, |ui| {
            // Centred, the fields show the offset the centring comes to.
            let mut centred = placed.map(|p| p.origin);
            let unit = PaperUnit::of(&draft.plot);
            let origin = match &mut centred {
                Some(origin) if controls.can_center && has_flag(draft, flags::PLOT_CENTERED) => {
                    origin
                }
                _ => &mut draft.plot.origin_mm,
            };
            widgets::field_label(ui, theme, "X");
            unit.field(ui, theme, &mut origin.x, false, 1.0, 54.0);
            widgets::field_label(ui, theme, "Y");
            unit.field(ui, theme, &mut origin.y, true, 1.0, 64.0);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{plot::PlotSpace, Document, LayoutId, PlotArea};

    /// The setup of a layout, its plot changed by `change` before it opens.
    fn opened(change: impl Fn(&mut loricad_core::PlotSettings)) -> PageDraft {
        let mut document = Document::from_entities([]);
        let (id, _): (LayoutId, _) = document.add_new_layout("A", 297.0, 210.0);
        let mut layouts = document.layouts().to_vec();
        change(&mut layouts[0].plot);
        document.set_layouts(layouts);
        PageDraft::of(&document, PlotSpace::Layout(id)).unwrap()
    }

    /// The texts of the rows `scale_rows` draws for `draft`.
    fn shown(draft: &mut PageDraft, in_mm: bool) -> String {
        let ctx = egui::Context::default();
        let theme = loricad_ui::Theme::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let controls = super::super::controls_of(draft);
            egui::Grid::new("rows").show(ui, |ui| {
                scale_rows(ui, &theme, draft, &controls, (None, in_mm));
            });
        });
        // Nothing paints here, so the font picture is not uploaded.
        out.textures_delta.clear();
        let mut texts = String::new();
        fn collect(shape: &egui::Shape, texts: &mut String) {
            match shape {
                egui::Shape::Text(t) => texts.push_str(&format!("{}|", t.galley.text())),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, texts)),
                _ => {}
            }
        }
        out.shapes
            .iter()
            .for_each(|s| collect(&s.shape, &mut texts));
        texts
    }

    #[test]
    fn a_layout_always_in_mm_has_no_scale_but_fit_for_an_area_of_it() {
        let mut draft = opened(|_| {});
        assert_eq!(shown(&mut draft, true), "");
        draft.plot.area = PlotArea::Extents;
        let texts = shown(&mut draft, true);
        assert!(texts.contains("Fit") && !texts.contains("units"), "{texts}");
        let texts = shown(&mut draft, false);
        assert!(texts.contains("Paper unit") && texts.contains("units"));
    }

    #[test]
    fn a_layout_not_plotted_1_to_1_keeps_its_scale_in_sight() {
        let metres = PlotScale::Custom {
            paper_units: 1000.0,
            drawing_units: 1.0,
        };
        let mut draft = opened(|p| p.scale = metres);
        assert!(shown(&mut draft, true).contains("units"));
        assert_eq!(draft.plot.scale, metres, "showing changes nothing");
        let mut draft = opened(|p| p.paper_units = PaperUnits::Inches);
        assert!(shown(&mut draft, true).contains("Paper unit"));
    }

    #[test]
    fn the_whole_sheet_again_is_plotted_1_to_1_not_fitted() {
        let mut draft = opened(|p| {
            p.area = PlotArea::Extents;
            p.scale = PlotScale::Standard {
                kind: StandardScale::Fit,
                value: 1.0,
            };
        });
        draft.plot.area = PlotArea::Layout;
        assert_eq!(shown(&mut draft, true), "");
        assert_eq!(draft.plot.scale, PlotScale::ONE_TO_ONE);
    }

    #[test]
    fn a_standard_scale_shows_as_a_ratio() {
        let half = |p: &mut loricad_core::PlotSettings| {
            p.scale = PlotScale::Standard {
                kind: StandardScale::Ratio(17),
                value: 0.5,
            }
        };
        assert_eq!(sides(&opened(half)), (1.0, 2.0));
        assert_eq!(sides(&opened(|_| {})), (1.0, 1.0));
    }
}
