//! The plot's margins, as the page is read: one value for all four sides
//! with the padlock closed, Left, Bottom, Right and Top with it open.
//!
//! A file (LoriCAD PDF or SVG) has no edge it cannot reach, so any margin
//! from 0 is allowed; a printer's margins are its own and are only shown.

use eframe::egui;
use loricad_core::PlotRotation;
use loricad_ui::{icons, widgets};

use super::PaperUnit;
use crate::layouts::PageDraft;
use rust_i18n::t;

/// The margins row of the Plot box: the caption, then the controls.
pub(super) fn margins_row(ui: &mut egui::Ui, theme: &loricad_ui::Theme, draft: &mut PageDraft) {
    widgets::field_label(ui, theme, &t!("Margins"));
    let (.., read) = draft.page_as_read();
    let mut margins = read;
    let unit = PaperUnit::of(&draft.plot);
    let same = margins.iter().all(|m| (m - margins[0]).abs() < 1e-9);
    let id = ui.make_persistent_id("plot_margins_linked");
    let wanted = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || true));
    // Different sides cannot be shown as one value, whatever was asked.
    let linked = wanted && same;
    ui.horizontal_wrapped(|ui| {
        let (icon, tip) = if linked {
            (
                icons::LAYER_LOCK,
                t!("One margin for all four sides; click to set each side"),
            )
        } else {
            (
                icons::LAYER_UNLOCK,
                t!("Each side its own margin; click for one margin"),
            )
        };
        if widgets::icon_toggle(ui, theme, icon, linked, &tip).clicked() {
            ui.data_mut(|d| d.insert_temp(id, !linked));
            if !linked {
                margins = [margins[0]; 4];
            }
        }
        if linked {
            let mut all = margins[0];
            unit.field(ui, theme, &mut all, true, 0.1, 74.0);
            if all != margins[0] {
                margins = [all; 4];
            }
        } else {
            for (side, value) in ["L", "B", "R", "T"].into_iter().zip(margins.iter_mut()) {
                ui.label(side);
                unit.field(ui, theme, value, false, 0.1, 40.0);
            }
        }
    });
    if margins != read {
        set_as_read(draft, margins.map(|m| m.max(0.0)));
    }
}

/// A printer's margins, shown but its own; nothing when it has none.
pub(super) fn printer_margins(ui: &mut egui::Ui, draft: &PageDraft) {
    let (.., m) = draft.page_as_read();
    if m.iter().all(|v| *v == 0.0) {
        return;
    }
    let unit = PaperUnit::of(&draft.plot);
    ui.small(t!(
        "Printable margins L %{l}, B %{b}, R %{r}, T %{t} %{unit}",
        l = unit.text(m[0], 1),
        b = unit.text(m[1], 1),
        r = unit.text(m[2], 1),
        t = unit.text(m[3], 1),
        unit = unit.name
    ));
}

/// Store margins given as the page is read (left, bottom, right, top) on the
/// paper as it feeds: the inverse of `page_as_read`.
pub(super) fn set_as_read(draft: &mut PageDraft, [left, bottom, right, top]: [f64; 4]) {
    draft.plot.margins_mm = match draft.plot.rotation {
        PlotRotation::CounterClockwise90 | PlotRotation::Clockwise90 => [top, left, bottom, right],
        PlotRotation::Degrees0 | PlotRotation::Degrees180 => [left, bottom, right, top],
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{LayoutId, PlotSettings};

    #[test]
    fn margins_given_as_read_come_back_as_read_whatever_the_turn() {
        for rotation in [
            PlotRotation::Degrees0,
            PlotRotation::CounterClockwise90,
            PlotRotation::Degrees180,
            PlotRotation::Clockwise90,
        ] {
            let mut plot = PlotSettings::for_layout(210.0, 297.0);
            plot.rotation = rotation;
            let mut draft = PageDraft {
                space: loricad_core::plot::PlotSpace::Layout(LayoutId(1)),
                name: "A".into(),
                width: 210.0,
                height: 297.0,
                plot,
                kept_scale: (1.0, 1.0),
                own_scale: false,
            };
            set_as_read(&mut draft, [1.0, 2.0, 3.0, 4.0]);
            assert_eq!(draft.page_as_read().2, [1.0, 2.0, 3.0, 4.0], "{rotation:?}");
            // Portrait to landscape and back: each margin stays on its edge
            // of the page as it is read.
            super::super::turn_page(&mut draft);
            assert_eq!(draft.page_as_read().2, [1.0, 2.0, 3.0, 4.0], "{rotation:?}");
            super::super::turn_page(&mut draft);
            assert_eq!(draft.page_as_read().2, [1.0, 2.0, 3.0, 4.0], "{rotation:?}");
        }
    }
}
