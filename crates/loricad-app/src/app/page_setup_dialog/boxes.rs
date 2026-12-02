//! The groups of controls the Page Setup and Plot dialogs share.

use eframe::egui;
use loricad_core::{
    paper_size, paper_size_name, plot_settings::flags, PlotArea, PlotRotation, PAPER_SIZES,
};
use loricad_ui::widgets;

use loricad_core::plot_settings::{DEVICE_PDF, DEVICE_SVG};

use crate::layouts::PageDraft;
use crate::plot_controls::control_state;
use loricad_ui::i18n::{tr, tr_in};
use loricad_ui::key;
use rust_i18n::t;

const CUSTOM: &str = key!("Custom");

/// Where the plot puts the drawing: the offset from the printable corner of
/// the page as it is read, and paper millimetres per drawing unit
/// (`loricad_core::plot::placed`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) struct Placed {
    pub origin: loricad_core::Point,
    pub scale: f64,
}

mod margins;
mod scale_offset;
mod stored;

pub(in crate::app) use stored::{shade_box, style_box};

/// What can be edited, for the setup being edited.
fn controls_of(draft: &PageDraft) -> crate::plot_controls::PlotControlState {
    control_state(
        &draft.plot,
        draft.space == loricad_core::plot::PlotSpace::Model,
    )
}

/// Page Setup's left column: the device, the paper and what is plotted.
pub(in crate::app) fn left_column(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    placed: Option<Placed>,
) {
    widgets::group_box(ui, theme, &t!("Printer/plotter"), |ui| {
        let shown = if draft.plot.device_name == "none_device" {
            key!("None").to_owned()
        } else {
            draft.plot.device_name.clone()
        };
        widgets::dropdown(
            ui,
            theme,
            "plot_device",
            &tr(&shown),
            ui.available_width(),
            |ui| {
                for (name, stored) in [
                    (key!("None"), "none_device"),
                    (DEVICE_PDF, DEVICE_PDF),
                    (DEVICE_SVG, DEVICE_SVG),
                ] {
                    if ui
                        .selectable_label(draft.plot.device_name == stored, tr(name))
                        .clicked()
                    {
                        draft.plot.device_name = stored.into();
                    }
                }
            },
        );
        ui.small(t!("System printers are chosen in the Plot dialog."));
    });
    ui.add_space(6.0);
    paper_box(ui, theme, draft);
    ui.add_space(6.0);
    let file = [DEVICE_PDF, DEVICE_SVG].contains(&draft.plot.device_name.as_str());
    plot_box(ui, theme, draft, None, file, placed);
}

/// Page Setup's right column: what is stored but not applied yet, and the options.
pub(in crate::app) fn right_column(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
) {
    options_box(ui, theme, draft, true);
    ui.add_space(6.0);
    style_box(ui, theme, draft);
    ui.add_space(6.0);
    shade_box(ui, theme, draft);
}

/// The plot options in two columns. `full` adds the two that no 2D plot
/// applies (plot styles, hiding), shown disabled.
pub(in crate::app) fn options_box(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    full: bool,
) {
    widgets::group_box(ui, theme, &t!("Options"), |ui| {
        let controls = controls_of(draft);
        ui.columns(2, |columns| {
            flag_checkbox(
                &mut columns[0],
                draft,
                flags::PRINT_LINEWEIGHTS,
                &t!("Plot lineweights"),
            );
            flag_checkbox(
                &mut columns[0],
                draft,
                flags::SCALE_LINEWEIGHTS,
                &t!("Scale lineweights"),
            );
            let mut paper_last = !has_flag(draft, flags::DRAW_VIEWPORTS_FIRST);
            let changed = columns[1]
                .add_enabled_ui(controls.can_paperspace_order, |ui| {
                    ui.checkbox(&mut paper_last, t!("Paperspace last"))
                        .changed()
                })
                .inner;
            if changed {
                set_flag(draft, flags::DRAW_VIEWPORTS_FIRST, !paper_last);
            }
            columns[1].add_enabled_ui(controls.can_paperspace_order, |ui| {
                flag_checkbox(
                    ui,
                    draft,
                    flags::PLOT_VIEWPORT_BORDERS,
                    &t!("Viewport borders"),
                );
            });
            if full {
                columns[0]
                    .add_enabled_ui(controls.can_edit_styles, |ui| {
                        flag_checkbox(ui, draft, flags::PLOT_PLOT_STYLES, &t!("Use plot styles"));
                    })
                    .response
                    .on_disabled_hover_text(t!("Plot style tables are not applied yet."));
                columns[1]
                    .add_enabled_ui(controls.can_hide_paperspace, |ui| {
                        flag_checkbox(ui, draft, flags::PLOT_HIDDEN, &t!("Hide paperspace"));
                    })
                    .response
                    .on_disabled_hover_text(t!("There are no hidden lines to remove in 2D."));
            }
        });
    });
}

/// Whether the sheet is a size of its own rather than a named paper.
fn is_custom(draft: &PageDraft) -> bool {
    draft.plot.canonical_media_name == CUSTOM
        || paper_size_name(draft.width, draft.height).is_none()
}

/// The paper: its name and size on one line, which way up it is on the next.
pub(in crate::app) fn paper_box(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
) {
    widgets::group_box(ui, theme, &t!("Paper"), |ui| {
        let custom = is_custom(draft);
        let landscape = draft.width >= draft.height;
        let current = if custom {
            CUSTOM
        } else {
            paper_size_name(draft.width, draft.height).unwrap_or(CUSTOM)
        };
        ui.horizontal(|ui| {
            widgets::dropdown(ui, theme, "paper_size", &tr(current), 130.0, |ui| {
                for (name, ..) in PAPER_SIZES {
                    if ui
                        .selectable_label(!custom && *name == current, tr(name))
                        .clicked()
                    {
                        if let Some((w, h)) = paper_size(name, landscape) {
                            (draft.width, draft.height) = (w, h);
                            draft.plot.canonical_media_name = (*name).into();
                        }
                    }
                }
                if ui.selectable_label(custom, tr(CUSTOM)).clicked() {
                    draft.plot.canonical_media_name = CUSTOM.into();
                }
            });
            if custom {
                widgets::number_field_width(ui, theme, &mut draft.width, "", 1.0, 64.0);
                ui.label("×");
                widgets::number_field_width(ui, theme, &mut draft.height, "mm", 1.0, 74.0);
            } else {
                // As the page is read: 297 × 210 for landscape A4, even when
                // the paper feeds portrait and the plot is turned on it.
                let (width, height, _) = draft.page_as_read();
                ui.label(
                    egui::RichText::new(format!("{width:.0} × {height:.0} mm"))
                        .color(theme.colors.text_weak),
                );
            }
        });
        orientation_row(ui, draft);
    });
}

/// Portrait or landscape, and upside-down.
fn orientation_row(ui: &mut egui::Ui, draft: &mut PageDraft) {
    let quarter = matches!(
        draft.plot.rotation,
        PlotRotation::CounterClockwise90 | PlotRotation::Clockwise90
    );
    // What lies across the page: the sheet's shape, turned by a quarter turn
    // if the plot is.
    let landscape = (draft.width >= draft.height) != quarter;
    ui.horizontal(|ui| {
        let (portrait_clicked, landscape_clicked) = (
            ui.radio(!landscape, t!("Portrait")).clicked(),
            ui.radio(landscape, t!("Landscape")).clicked(),
        );
        if (portrait_clicked && landscape) || (landscape_clicked && !landscape) {
            turn_page(draft);
        }
        let mut upside = matches!(
            draft.plot.rotation,
            PlotRotation::Degrees180 | PlotRotation::Clockwise90
        );
        if ui.checkbox(&mut upside, t!("Upside-down")).changed() {
            draft.plot.rotation = match (draft.plot.rotation, upside) {
                (PlotRotation::Degrees0 | PlotRotation::Degrees180, true) => {
                    PlotRotation::Degrees180
                }
                (PlotRotation::Degrees0 | PlotRotation::Degrees180, false) => {
                    PlotRotation::Degrees0
                }
                (_, true) => PlotRotation::Clockwise90,
                (_, false) => PlotRotation::CounterClockwise90,
            };
        }
    });
}

/// What is plotted and how big: the area, the scale and the offset as one
/// form, a caption and its controls on each row.
/// With `pick`, a Window area gets a Pick button that sets it to true.
/// For a `file` device (PDF, SVG) the margins can be changed; a printer's
/// are only shown. `placed` is where the plot puts the drawing, shown in the
/// offset and scale fields that Center and Fit turn off.
pub(in crate::app) fn plot_box(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    pick: Option<&mut bool>,
    file: bool,
    placed: Option<Placed>,
) {
    widgets::group_box(ui, theme, &t!("Plot"), |ui| {
        let controls = controls_of(draft);
        egui::Grid::new("plot_form")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                widgets::field_label(ui, theme, &tr_in(key!("plot: Area")));
                let window = matches!(draft.plot.area, PlotArea::Window { .. });
                // The button first, from the right: the dropdown takes the rest.
                let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(
                    size,
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if let (Some(pick), true) = (pick, window) {
                            if widgets::secondary_button(ui, theme, &t!("Pick")).clicked() {
                                *pick = true;
                            }
                        }
                        let room = ui.available_width();
                        area_dropdown(ui, theme, draft, room);
                    },
                );
                ui.end_row();
                if let PlotArea::Window { first, second } = &mut draft.plot.area {
                    for (caption, point) in
                        [(key!("plot: From"), first), (key!("plot: To"), second)]
                    {
                        widgets::field_label(ui, theme, &tr_in(caption));
                        ui.horizontal(|ui| {
                            widgets::number_field_width(ui, theme, &mut point.x, "", 1.0, 90.0);
                            widgets::number_field_width(ui, theme, &mut point.y, "", 1.0, 90.0);
                        });
                        ui.end_row();
                    }
                }
                widgets::field_label(ui, theme, &t!("Scale"));
                scale_offset::scale_row(ui, theme, draft, &controls, placed);
                ui.end_row();
                widgets::field_label(ui, theme, &tr_in(key!("plot: Offset")));
                scale_offset::offset_row(ui, theme, draft, &controls, placed);
                ui.end_row();
                if file {
                    margins::margins_row(ui, theme, draft);
                    ui.end_row();
                }
            });
        let (.., m) = draft.page_as_read();
        if !file && m.iter().any(|v| *v != 0.0) {
            let mm = |v: f64| format!("{v:.1}");
            ui.small(t!(
                "Printable margins L %{l}, B %{b}, R %{r}, T %{t} mm",
                l = mm(m[0]),
                b = mm(m[1]),
                r = mm(m[2]),
                t = mm(m[3])
            ));
        }
    });
}

fn area_dropdown(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut PageDraft, width: f32) {
    let current = area_name(&draft.plot.area);
    widgets::dropdown(ui, theme, "plot_area", &tr(current), width, |ui| {
        // Display and named views cannot be plotted yet, so they are not
        // offered; a model has no sheet to plot and no limits.
        let model = draft.space == loricad_core::plot::PlotSpace::Model;
        let choices: &[&str] = if model {
            &[key!("Extents"), key!("Window")]
        } else {
            &[
                key!("Layout"),
                key!("Extents"),
                key!("Limits"),
                key!("Window"),
            ]
        };
        for name in choices {
            if ui.selectable_label(*name == current, tr(name)).clicked() {
                draft.plot.area = match *name {
                    "Extents" => PlotArea::Extents,
                    "Limits" => PlotArea::Limits,
                    "Window" => PlotArea::Window {
                        first: loricad_core::Point::new(0.0, 0.0),
                        second: loricad_core::Point::new(draft.width, draft.height),
                    },
                    _ => PlotArea::Layout,
                };
            }
        }
    });
}

/// Turn the page a quarter: swap the sheet's sides, or, when the plot is
/// already turned on the sheet, undo that turn (keeping upside-down). The
/// margins stay with the edges of the page as it is read.
fn turn_page(draft: &mut PageDraft) {
    let (.., read) = draft.page_as_read();
    match draft.plot.rotation {
        PlotRotation::CounterClockwise90 => draft.plot.rotation = PlotRotation::Degrees0,
        PlotRotation::Clockwise90 => draft.plot.rotation = PlotRotation::Degrees180,
        _ => std::mem::swap(&mut draft.width, &mut draft.height),
    }
    margins::set_as_read(draft, read);
}

pub(super) fn area_name(area: &PlotArea) -> &'static str {
    match area {
        PlotArea::Display => key!("Display"),
        PlotArea::Extents => key!("Extents"),
        PlotArea::Limits => key!("Limits"),
        PlotArea::View(_) => key!("View"),
        PlotArea::Window { .. } => key!("Window"),
        PlotArea::Layout => key!("Layout"),
    }
}

pub(super) fn has_flag(draft: &PageDraft, flag: u16) -> bool {
    draft.plot.flags & flag != 0
}
pub(super) fn set_flag(draft: &mut PageDraft, flag: u16, on: bool) {
    if on {
        draft.plot.flags |= flag;
    } else {
        draft.plot.flags &= !flag;
    }
}
pub(super) fn flag_checkbox(ui: &mut egui::Ui, draft: &mut PageDraft, flag: u16, label: &str) {
    let mut on = has_flag(draft, flag);
    if ui.checkbox(&mut on, label).changed() {
        set_flag(draft, flag, on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{LayoutId, PlotSettings};

    fn draft(width: f64, height: f64, rotation: PlotRotation) -> PageDraft {
        let mut plot = PlotSettings::for_layout(width, height);
        plot.rotation = rotation;
        PageDraft {
            space: loricad_core::plot::PlotSpace::Layout(LayoutId(1)),
            name: "A".into(),
            width,
            height,
            plot,
            kept_scale: (1.0, 1.0),
        }
    }

    #[test]
    fn turning_the_page_swaps_the_sheet_and_never_also_rotates_the_plot() {
        let mut d = draft(420.0, 297.0, PlotRotation::Degrees0);
        turn_page(&mut d);
        assert_eq!(
            (d.width, d.height, d.plot.rotation),
            (297.0, 420.0, PlotRotation::Degrees0)
        );
    }

    #[test]
    fn a_plot_already_turned_on_the_sheet_is_turned_back_first() {
        let mut d = draft(420.0, 297.0, PlotRotation::CounterClockwise90);
        turn_page(&mut d);
        assert_eq!((d.width, d.plot.rotation), (420.0, PlotRotation::Degrees0));
        let mut d = draft(420.0, 297.0, PlotRotation::Clockwise90);
        turn_page(&mut d);
        assert_eq!(d.plot.rotation, PlotRotation::Degrees180);
    }
}
