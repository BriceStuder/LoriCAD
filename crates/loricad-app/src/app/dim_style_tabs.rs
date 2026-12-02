//! The tabs of the Dimension Style dialog. Each one shows the controls whose
//! values the style keeps and says so about the rest, rather than showing
//! controls that do nothing.

use eframe::egui::{self, RichText};
use loricad_core::units::MAX_PRECISION;
use loricad_core::{AngleFormat, Arrow, Document, LengthFormat, Units};
use loricad_ui::i18n::{tr, tr_in};
use loricad_ui::{key, widgets, Theme};
use rust_i18n::t;

use crate::dim_style_draft::{alignment, Draft};

#[path = "dim_style_tabs_more.rs"]
pub(super) mod more;

const LABEL_WIDTH: f32 = 150.0;
pub(super) const FIELD_WIDTH: f32 = 170.0;

/// AutoCAD's tab names, in its order.
pub(super) const TABS: [&str; 7] = [
    key!("Lines"),
    key!("Symbols and Arrows"),
    key!("Text"),
    key!("Fit"),
    key!("Primary Units"),
    key!("Alternate Units"),
    key!("Tolerances"),
];

const VERTICAL: [&str; 5] = [
    key!("Centered"),
    key!("Above"),
    key!("Outside"),
    "JIS",
    key!("Below"),
];
const HORIZONTAL: [&str; 5] = [
    key!("Centered"),
    key!("At Ext Line 1"),
    key!("At Ext Line 2"),
    key!("Over Ext Line 1"),
    key!("Over Ext Line 2"),
];
const SEPARATORS: [(char, &str); 3] = [
    ('.', key!("'.' (Period)")),
    (',', key!("',' (Comma)")),
    (' ', key!("' ' (Space)")),
];
/// A caption and a control on one row; `label` is English, marked with
/// `key!`, and shown translated, as are the labels of [`choice`] and
/// [`radios`].
pub(super) fn row(ui: &mut egui::Ui, theme: &Theme, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [LABEL_WIDTH, 24.0],
            egui::Label::new(RichText::new(tr(label)).color(theme.colors.text)),
        );
        add(ui);
    });
    ui.add_space(4.0);
}

/// A drop-down over `labels`, choosing an index.
pub(super) fn choice(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: &str,
    labels: &[&str],
    value: &mut usize,
) {
    let shown = labels
        .get(*value)
        .map_or_else(String::new, |l| tr_in(l).into_owned());
    widgets::dropdown(ui, theme, id, &shown, FIELD_WIDTH, |ui| {
        for (i, label) in labels.iter().enumerate() {
            ui.selectable_value(value, i, tr_in(label));
        }
    });
}

/// A length: a number that cannot go below zero.
pub(super) fn length(ui: &mut egui::Ui, theme: &Theme, value: &mut f64) {
    widgets::number_field(ui, theme, value, "", 0.05);
    if !value.is_finite() || *value < 0.0 {
        *value = 0.0;
    }
}

pub(super) fn radios(ui: &mut egui::Ui, labels: &[&str], value: &mut usize) {
    for (i, label) in labels.iter().enumerate() {
        if ui.radio(*value == i, tr_in(label)).clicked() {
            *value = i;
        }
        ui.add_space(2.0);
    }
}

pub(super) fn lines(ui: &mut egui::Ui, theme: &Theme, draft: &mut Draft) {
    let s = &mut draft.style;
    widgets::group_box(ui, theme, &t!("Dimension lines"), |ui| {
        ui.horizontal(|ui| {
            ui.label(t!("Suppress:"));
            ui.checkbox(&mut s.suppress_line[0], t!("Dim line 1"));
            ui.checkbox(&mut s.suppress_line[1], t!("Dim line 2"));
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Extension lines"), |ui| {
        row(ui, theme, key!("Extend beyond dim lines:"), |ui| {
            length(ui, theme, &mut s.ext_extend)
        });
        row(ui, theme, key!("Offset from origin:"), |ui| {
            length(ui, theme, &mut s.ext_offset)
        });
        ui.horizontal(|ui| {
            ui.label(t!("Suppress:"));
            ui.checkbox(&mut s.suppress_ext[0], t!("Ext line 1"));
            ui.checkbox(&mut s.suppress_ext[1], t!("Ext line 2"));
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Fixed length extension lines"), |ui| {
        let mut on = s.ext_fixed.is_some();
        ui.checkbox(&mut on, t!("Fixed length extension lines"));
        let mut fixed = s.ext_fixed.unwrap_or(1.0);
        ui.add_enabled_ui(on, |ui| {
            row(ui, theme, key!("Length:"), |ui| {
                length(ui, theme, &mut fixed)
            });
        });
        s.ext_fixed = on.then_some(fixed.max(1e-6));
    });
    ui.add_space(8.0);
    note(
        ui,
        theme,
        key!("Colour, linetype and lineweight are not kept by the style yet."),
    );
}

pub(super) fn symbols(ui: &mut egui::Ui, theme: &Theme, draft: &mut Draft) {
    let s = &mut draft.style;
    widgets::group_box(ui, theme, &t!("Arrowheads"), |ui| {
        let mut kind = Arrow::ALL.iter().position(|a| *a == s.arrow).unwrap_or(0);
        let labels = Arrow::ALL.map(Arrow::label);
        row(ui, theme, key!("Arrowheads:"), |ui| {
            choice(ui, theme, "dim_arrow", &labels, &mut kind)
        });
        s.arrow = Arrow::ALL.get(kind).copied().unwrap_or(Arrow::Closed);
        let mut second = s
            .arrow2
            .and_then(|a| Arrow::ALL.iter().position(|b| *b == a))
            .map_or(0, |i| i + 1);
        let mut names = vec![key!("Same as first")];
        names.extend(labels);
        row(ui, theme, key!("Second:"), |ui| {
            choice(ui, theme, "dim_arrow2", &names, &mut second)
        });
        s.arrow2 = second
            .checked_sub(1)
            .and_then(|i| Arrow::ALL.get(i).copied());
        row(ui, theme, key!("Arrow size:"), |ui| {
            length(ui, theme, &mut s.arrow_size)
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Center marks"), |ui| {
        let mut mark = match s.centre_mark {
            m if m > 0.0 => 1,
            m if m < 0.0 => 2,
            _ => 0,
        };
        let before = mark;
        radios(ui, &[key!("None"), key!("Mark"), key!("Line")], &mut mark);
        let size = s.centre_mark.abs();
        match (mark, before) {
            (0, _) => s.centre_mark = 0.0,
            (m, b) if m != b => {
                let size = if size > 0.0 { size } else { 2.5 };
                s.centre_mark = if m == 1 { size } else { -size };
            }
            _ => {}
        }
        ui.add_enabled_ui(mark != 0, |ui| {
            row(ui, theme, key!("Size:"), |ui| {
                let mut shown = s.centre_mark.abs();
                length(ui, theme, &mut shown);
                s.centre_mark = if mark == 2 { -shown } else { shown };
            });
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Arc length symbol"), |ui| {
        let mut at = usize::from(s.arc_symbol.min(2));
        radios(
            ui,
            &[
                key!("Preceding dimension text"),
                key!("Above dimension text"),
                key!("None"),
            ],
            &mut at,
        );
        s.arc_symbol = at as u8;
    });
    ui.add_space(8.0);
    note(
        ui,
        theme,
        key!("Leader arrowheads, custom arrowhead blocks and dimension breaks are not kept by the style yet."),
    );
}

pub(super) fn text(ui: &mut egui::Ui, theme: &Theme, draft: &mut Draft, document: &Document) {
    let want = &mut draft.want_text_styles;
    let s = &mut draft.style;
    widgets::group_box(ui, theme, &t!("Text appearance"), |ui| {
        row(ui, theme, key!("Text style:"), |ui| {
            let styles = document.text_styles();
            let name = styles
                .iter()
                .find(|t| t.id == s.text_style)
                .map_or("Standard", |t| t.name.as_str());
            widgets::dropdown(
                ui,
                theme,
                "dim_text_style",
                name,
                FIELD_WIDTH - 36.0,
                |ui| {
                    for style in styles {
                        ui.selectable_value(&mut s.text_style, style.id, &style.name);
                    }
                },
            );
            if widgets::secondary_button(ui, theme, "...").clicked() {
                *want = true;
            }
        });
        row(ui, theme, key!("Text height:"), |ui| {
            widgets::number_field(ui, theme, &mut s.text_height, "", 0.05);
            s.text_height = s.text_height.max(1e-6);
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Text background"), |ui| {
        ui.checkbox(&mut s.text_fill, t!("Fill with the window colour"));
        ui.checkbox(&mut s.text_frame, t!("Draw frame around text"));
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Text placement"), |ui| {
        let mut vertical = usize::from(s.text_above.min(4));
        row(ui, theme, key!("Vertical:"), |ui| {
            choice(ui, theme, "dim_text_vertical", &VERTICAL, &mut vertical)
        });
        s.text_above = vertical as u8;
        let mut horizontal = usize::from(s.text_just.min(4));
        row(ui, theme, key!("Horizontal:"), |ui| {
            choice(
                ui,
                theme,
                "dim_text_horizontal",
                &HORIZONTAL,
                &mut horizontal,
            )
        });
        s.text_just = horizontal as u8;
        row(ui, theme, key!("Offset from dim line:"), |ui| {
            length(ui, theme, &mut s.text_gap)
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Text alignment"), |ui| {
        let mut how = alignment::of(s);
        radios(
            ui,
            &[
                key!("Horizontal"),
                key!("Aligned with dimension line"),
                key!("ISO standard"),
            ],
            &mut how,
        );
        alignment::set(s, how);
    });
    ui.add_space(6.0);
    note(
        ui,
        theme,
        key!("Text colour, fill colour and view direction are not kept by the style yet."),
    );
}

pub(super) fn primary(ui: &mut egui::Ui, theme: &Theme, draft: &mut Draft) {
    let Draft {
        style: s,
        prefix,
        suffix,
        ..
    } = draft;
    let mut post_changed = false;
    widgets::group_box(ui, theme, &t!("Linear dimensions"), |ui| {
        let mut format = LengthFormat::ALL
            .iter()
            .position(|f| *f == s.length_format)
            .unwrap_or(1);
        let names = LengthFormat::ALL.map(LengthFormat::label);
        row(ui, theme, key!("Unit format:"), |ui| {
            choice(ui, theme, "dim_unit_format", &names, &mut format)
        });
        s.length_format = LengthFormat::ALL.get(format).copied().unwrap_or_default();
        row(ui, theme, key!("Precision:"), |ui| {
            let now = Units::length_precision_label(s.length_format, s.precision);
            widgets::dropdown(ui, theme, "dim_precision", &now, FIELD_WIDTH, |ui| {
                for p in 0..=MAX_PRECISION {
                    let label = Units::length_precision_label(s.length_format, p);
                    ui.selectable_value(&mut s.precision, p, label);
                }
            });
        });
        let decimal = s.length_format == LengthFormat::Decimal;
        ui.add_enabled_ui(decimal, |ui| {
            row(ui, theme, key!("Decimal separator:"), |ui| {
                let shown = SEPARATORS
                    .iter()
                    .find(|(c, _)| *c == s.decimal_separator)
                    .map_or(key!("'.' (Period)"), |(_, label)| *label);
                widgets::dropdown(ui, theme, "dim_separator", &tr(shown), FIELD_WIDTH, |ui| {
                    for (c, label) in SEPARATORS {
                        ui.selectable_value(&mut s.decimal_separator, c, tr(label));
                    }
                });
            });
        });
        row(ui, theme, key!("Round off:"), |ui| {
            length(ui, theme, &mut s.round_to)
        });
        row(ui, theme, key!("Prefix:"), |ui| {
            post_changed |= widgets::text_field(ui, theme, prefix, "").changed();
        });
        row(ui, theme, key!("Suffix:"), |ui| {
            post_changed |= widgets::text_field(ui, theme, suffix, "").changed();
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Measurement scale"), |ui| {
        row(ui, theme, key!("Scale factor:"), |ui| {
            widgets::number_field(ui, theme, &mut s.linear_factor, "", 0.05);
            if !s.linear_factor.is_finite() || s.linear_factor == 0.0 {
                s.linear_factor = 1.0;
            }
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Angular dimensions"), |ui| {
        let mut format = AngleFormat::ALL
            .iter()
            .position(|f| *f == s.angle_format)
            .unwrap_or(0);
        let names = AngleFormat::ALL.map(AngleFormat::label);
        row(ui, theme, key!("Units format:"), |ui| {
            choice(ui, theme, "dim_angle_format", &names, &mut format)
        });
        s.angle_format = AngleFormat::ALL.get(format).copied().unwrap_or_default();
        row(ui, theme, key!("Precision:"), |ui| {
            let now = Units::angle_precision_label(s.angle_format, s.angle_precision);
            widgets::dropdown(ui, theme, "dim_angle_precision", &now, FIELD_WIDTH, |ui| {
                for p in 0..=MAX_PRECISION {
                    let label = Units::angle_precision_label(s.angle_format, p);
                    ui.selectable_value(&mut s.angle_precision, p, label);
                }
            });
        });
    });
    ui.add_space(8.0);
    widgets::group_box(ui, theme, &t!("Zero suppression"), |ui| {
        ui.add_enabled_ui(s.length_format == LengthFormat::Decimal, |ui| {
            ui.checkbox(&mut s.trim_zeros, t!("Trailing"));
        });
    });
    if post_changed {
        draft.sync_post();
    }
}

fn note(ui: &mut egui::Ui, theme: &Theme, text: &str) {
    ui.add(egui::Label::new(
        RichText::new(tr(text))
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
    ));
}
