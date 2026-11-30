//! The groups of controls that hold settings no plot applies yet. They are
//! shown disabled in Page Setup (and not at all in the Plot dialog) with the
//! stored values kept.

use eframe::egui;
use opendraft_core::{plot_settings::flags, ShadePlotMode, ShadeResolution};
use opendraft_ui::widgets;

use super::flag_checkbox;
use crate::layouts::PageDraft;
use crate::plot_controls::control_state;
use opendraft_ui::i18n::tr;
use opendraft_ui::key;
use rust_i18n::t;

pub(in crate::app) fn style_box(
    ui: &mut egui::Ui,
    theme: &opendraft_ui::Theme,
    draft: &mut PageDraft,
) {
    widgets::group_box(ui, theme, &t!("Plot style table (pen assignments)"), |ui| {
        let editable = super::controls_of(draft).can_edit_styles;
        ui.add_enabled_ui(editable, |ui| {
            widgets::text_field(ui, theme, &mut draft.plot.style_sheet, &t!("None"));
            flag_checkbox(
                ui,
                draft,
                flags::SHOW_PLOT_STYLES,
                &t!("Display plot styles"),
            );
        });
        ui.small(t!(
            "Plot style tables are not applied yet; any stored name is kept."
        ));
    });
}

pub(in crate::app) fn shade_box(
    ui: &mut egui::Ui,
    theme: &opendraft_ui::Theme,
    draft: &mut PageDraft,
) {
    widgets::group_box(ui, theme, &t!("Shaded viewport options"), |ui| {
        let editable = control_state(&draft.plot, false).can_edit_shade_dpi;
        ui.add_enabled_ui(editable, |ui| shade_controls(ui, theme, draft))
            .response
            .on_disabled_hover_text(t!(
                "Shaded viewports do not exist in 2D; the stored values are kept."
            ));
        ui.small(t!(
            "Shaded viewports do not exist in 2D; stored values are kept."
        ));
    });
}

fn shade_controls(ui: &mut egui::Ui, theme: &opendraft_ui::Theme, draft: &mut PageDraft) {
    {
        let mode = match draft.plot.shade.mode {
            ShadePlotMode::AsDisplayed => key!("As displayed"),
            ShadePlotMode::Wireframe => key!("Wireframe"),
            ShadePlotMode::Hidden => key!("Hidden"),
            ShadePlotMode::Rendered => key!("Rendered"),
        };
        widgets::dropdown(
            ui,
            theme,
            "shade_mode",
            &tr(mode),
            ui.available_width(),
            |ui| {
                for (name, value) in [
                    (key!("As displayed"), ShadePlotMode::AsDisplayed),
                    (key!("Wireframe"), ShadePlotMode::Wireframe),
                    (key!("Hidden"), ShadePlotMode::Hidden),
                    (key!("Rendered"), ShadePlotMode::Rendered),
                ] {
                    if ui.selectable_label(name == mode, tr(name)).clicked() {
                        draft.plot.shade.mode = value;
                    }
                }
            },
        );
        let quality = quality_name(draft.plot.shade.resolution);
        widgets::dropdown(
            ui,
            theme,
            "shade_quality",
            &tr(quality),
            ui.available_width(),
            |ui| {
                for (name, value) in [
                    (key!("Draft"), ShadeResolution::Draft),
                    (key!("Preview"), ShadeResolution::Preview),
                    (key!("Normal"), ShadeResolution::Normal),
                    (key!("Presentation"), ShadeResolution::Presentation),
                    (key!("Maximum"), ShadeResolution::Maximum),
                    (key!("Custom"), ShadeResolution::Custom),
                ] {
                    if ui.selectable_label(name == quality, tr(name)).clicked() {
                        draft.plot.shade.resolution = value;
                    }
                }
            },
        );
        if draft.plot.shade.resolution == ShadeResolution::Custom {
            let mut dpi = f64::from(draft.plot.shade.custom_dpi);
            widgets::number_field(ui, theme, &mut dpi, key!("DPI"), 25.0);
            draft.plot.shade.custom_dpi = dpi.round().clamp(100.0, 32767.0) as u16;
        }
    }
}

fn quality_name(value: ShadeResolution) -> &'static str {
    match value {
        ShadeResolution::Draft => key!("Draft"),
        ShadeResolution::Preview => key!("Preview"),
        ShadeResolution::Normal => key!("Normal"),
        ShadeResolution::Presentation => key!("Presentation"),
        ShadeResolution::Maximum => key!("Maximum"),
        ShadeResolution::Custom => key!("Custom"),
    }
}
