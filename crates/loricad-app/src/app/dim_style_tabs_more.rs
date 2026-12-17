//! The Fit, Alternate Units and Tolerances tabs of the Dimension Style dialog.

use eframe::egui;
use loricad_core::units::MAX_PRECISION;
use loricad_core::{DimStyle, Units};
use loricad_ui::{key, widgets, Theme};
use rust_i18n::t;

use super::{choice, radios, row, FIELD_WIDTH};
use crate::colour_ui::{self, Pick};
use crate::dim_style_draft::Draft;
use crate::dim_vars_extra::{fill_mode, set_fill_mode};

const FILLS: [&str; 3] = [key!("None"), key!("Window colour"), key!("Other colour")];

/// `DIMATFIT` values in the order AutoCAD lists the choices.
const FIT_ORDER: [u8; 4] = [3, 1, 2, 0];
const FIT_CHOICES: [&str; 5] = [
    key!("Either text or arrows (best fit)"),
    key!("Arrows"),
    key!("fit: Text"),
    key!("Both text and arrows"),
    key!("Always keep text between ext lines"),
];
const MOVED_TEXT: [&str; 3] = [
    key!("Beside the dimension line"),
    key!("Over dimension line, with leader"),
    key!("Over dimension line, without leader"),
];

pub(in crate::app) fn fit(ui: &mut egui::Ui, theme: &Theme, draft: &mut Draft) {
    let s = &mut draft.style;
    widgets::group_box(ui, theme, &t!("Fit options"), |ui| {
        widgets::field_label(
            ui,
            theme,
            &t!("If there isn't enough room to place both text and arrows inside extension lines, the first thing to move outside is:"),
        );
        ui.add_space(4.0);
        let mut at = if s.text_inside {
            4
        } else {
            FIT_ORDER.iter().position(|c| *c == s.fit).unwrap_or(0)
        };
        radios(ui, &FIT_CHOICES, &mut at);
        if at == 4 {
            s.text_inside = true;
        } else {
            s.text_inside = false;
            s.fit = FIT_ORDER.get(at).copied().unwrap_or(3);
        }
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Text placement"), |ui| {
        widgets::field_label(
            ui,
            theme,
            &t!("When text is not in the default position, place it:"),
        );
        ui.add_space(4.0);
        let mut at = usize::from(s.text_move.min(2));
        radios(ui, &MOVED_TEXT, &mut at);
        s.text_move = at as u8;
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Scale for dimension features"), |ui| {
        row(ui, theme, key!("Use overall scale of:"), |ui| {
            widgets::number_field(ui, theme, &mut s.scale, "", 0.1);
            s.scale = s.scale.max(1e-6);
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Fine tuning"), |ui| {
        ui.checkbox(&mut s.force_line, t!("Draw dim line between ext lines"));
    });
}

pub(in crate::app) fn alternate(ui: &mut egui::Ui, theme: &Theme, draft: &mut Draft) {
    let s = &mut draft.style;
    ui.checkbox(&mut s.alt_on, t!("Display alternate units"));
    ui.add_space(8.0);
    ui.add_enabled_ui(s.alt_on, |ui| {
        widgets::group_box(ui, theme, &t!("Alternate units"), |ui| {
            row(ui, theme, key!("Precision:"), |ui| {
                let now = Units::length_precision_label(s.length_format, s.alt_precision);
                widgets::dropdown(ui, theme, "dim_alt_precision", &now, FIELD_WIDTH, |ui| {
                    for p in 0..=MAX_PRECISION {
                        let label = Units::length_precision_label(s.length_format, p);
                        ui.selectable_value(&mut s.alt_precision, p, label);
                    }
                });
            });
            row(ui, theme, key!("Multiplier for alt units:"), |ui| {
                widgets::number_field(ui, theme, &mut s.alt_factor, "", 0.05);
                if !s.alt_factor.is_finite() || s.alt_factor == 0.0 {
                    s.alt_factor = 25.4;
                }
            });
            row(ui, theme, key!("Suffix:"), |ui| {
                widgets::text_field(ui, theme, &mut s.alt_post, "");
            });
        });
    });
}

pub(in crate::app) fn tolerances(ui: &mut egui::Ui, theme: &Theme, draft: &mut Draft) {
    let s = &mut draft.style;
    widgets::group_box(ui, theme, &t!("Tolerance format"), |ui| {
        const METHODS: [&str; 4] = [
            key!("None"),
            key!("Symmetrical"),
            key!("Deviation"),
            key!("Limits"),
        ];
        let mut method = usize::from(s.tol_mode);
        row(ui, theme, key!("Method:"), |ui| {
            choice(ui, theme, "dim_tol_method", &METHODS, &mut method)
        });
        s.tol_mode = method.min(3) as u8;
        ui.add_enabled_ui(s.tol_mode != 0, |ui| {
            row(ui, theme, key!("Precision:"), |ui| {
                let now = Units::length_precision_label(s.length_format, s.tol_precision);
                widgets::dropdown(ui, theme, "dim_tol_precision", &now, FIELD_WIDTH, |ui| {
                    for p in 0..=MAX_PRECISION {
                        let label = Units::length_precision_label(s.length_format, p);
                        ui.selectable_value(&mut s.tol_precision, p, label);
                    }
                });
            });
            row(ui, theme, key!("Upper value:"), |ui| {
                widgets::number_field(ui, theme, &mut s.tol_plus, "", 0.01);
            });
            ui.add_enabled_ui(s.tol_mode != 1, |ui| {
                row(ui, theme, key!("Lower value:"), |ui| {
                    widgets::number_field(ui, theme, &mut s.tol_minus, "", 0.01);
                });
            });
            row(ui, theme, key!("Scaling for height:"), |ui| {
                widgets::number_field(ui, theme, &mut s.tol_scale, "", 0.05);
                if !s.tol_scale.is_finite() || s.tol_scale <= 0.0 {
                    s.tol_scale = 1.0;
                }
            });
            // A symmetrical tolerance is not stacked.
            ui.add_enabled_ui(s.tol_mode != 1, |ui| {
                const PLACES: [&str; 3] = [key!("Bottom"), key!("Middle"), key!("Top")];
                let mut place = usize::from(s.tol_just);
                row(ui, theme, key!("Vertical position:"), |ui| {
                    choice(ui, theme, "dim_tol_just", &PLACES, &mut place)
                });
                s.tol_just = place.min(2) as u8;
            });
        });
        if s.tol_mode == 1 {
            s.tol_minus = s.tol_plus;
        }
    });
}

/// What is behind the text: nothing, the window's colour or one of its own.
pub(super) fn text_fill(ui: &mut egui::Ui, theme: &Theme, s: &mut DimStyle) {
    let before = usize::from(fill_mode(s));
    let mut fill = before;
    row(ui, theme, key!("Fill:"), |ui| {
        choice(ui, theme, "dim_text_fill", &FILLS, &mut fill)
    });
    if fill != before {
        set_fill_mode(s, fill as u8);
    }
    if let Some(color) = &mut s.text_fill_color {
        row(ui, theme, key!("Fill colour:"), |ui| {
            let (id, size) = (
                ui.scope_id().with("dim_fill"),
                egui::vec2(FIELD_WIDTH, 22.0),
            );
            let name = colour_ui::name(*color);
            let picked = colour_ui::field(ui, theme, id, size, Some(*color), &name, false);
            if let Some(Pick::Color(new)) = picked {
                *color = new;
            }
        });
    }
}
