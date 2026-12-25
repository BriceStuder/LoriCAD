//! The plot style table of a page setup: the built-in ones by what they do,
//! and one from the drawing that LoriCAD does not have by its name.

use eframe::egui;
use loricad_core::plot::StyleTable;
use loricad_core::plot_settings::flags;
use loricad_ui::i18n::{tr, tr_in};
use loricad_ui::{key, widgets};
use rust_i18n::t;

use super::{controls_of, flag_checkbox, has_flag, set_flag};
use crate::layouts::PageDraft;

/// What a built-in table is called in the list; nothing for one that is not.
fn label(table: StyleTable) -> Option<&'static str> {
    Some(match table {
        StyleTable::None => key!("plot style table: None"),
        StyleTable::Acad => key!("In color (acad.ctb)"),
        StyleTable::Monochrome => key!("Black and white (monochrome.ctb)"),
        StyleTable::Grayscale => key!("Grayscale (grayscale.ctb)"),
        StyleTable::Unknown => return None,
    })
}

/// Use the table called `name`. Choosing one asks for it to be applied, so
/// "Use plot styles" comes on with it.
fn choose(draft: &mut PageDraft, name: &str) {
    draft.plot.style_sheet = name.to_owned();
    if !name.is_empty() {
        set_flag(draft, flags::PLOT_PLOT_STYLES, true);
    }
}

/// What the user should know about the table chosen: that it is not applied,
/// or that LoriCAD does not have it.
fn remark(draft: &PageDraft) -> Option<String> {
    let table = StyleTable::named(&draft.plot.style_sheet);
    match table {
        StyleTable::None => None,
        _ if !has_flag(draft, flags::PLOT_PLOT_STYLES) => {
            Some(t!("Not applied: \"Use plot styles\" is off.").into_owned())
        }
        StyleTable::Unknown => Some(
            t!("LoriCAD does not have this table: the plot keeps the drawing's colors. Its name stays in the drawing.")
                .into_owned(),
        ),
        _ => None,
    }
}

/// `full` adds "Display plot styles", which no layout does yet, shown
/// disabled.
pub(super) fn style_box(
    ui: &mut egui::Ui,
    theme: &loricad_ui::Theme,
    draft: &mut PageDraft,
    full: bool,
) {
    widgets::group_box(ui, theme, &t!("Plot style table (pen assignments)"), |ui| {
        let current = StyleTable::named(&draft.plot.style_sheet);
        let shown = match label(current) {
            Some(label) => tr_in(label).into_owned(),
            None => draft.plot.style_sheet.clone(),
        };
        let width = ui.available_width();
        widgets::dropdown(ui, theme, "plot_style_table", &shown, width, |ui| {
            if current == StyleTable::Unknown {
                // The drawing's own stays in the list while it is the choice.
                let _ = ui.selectable_label(true, &shown);
            }
            for table in [StyleTable::None].into_iter().chain(StyleTable::BUILT_IN) {
                let name = label(table).map(tr_in).unwrap_or_default();
                if ui.selectable_label(table == current, name).clicked() {
                    choose(draft, table.file_name());
                }
            }
        });
        if let Some(remark) = remark(draft) {
            ui.small(remark);
        }
        if full {
            let shows = controls_of(draft).can_display_styles;
            ui.add_enabled_ui(shows, |ui| {
                flag_checkbox(
                    ui,
                    draft,
                    flags::SHOW_PLOT_STYLES,
                    &t!("Display plot styles"),
                );
            })
            .response
            .on_disabled_hover_text(tr(key!(
                "Plot styles are applied when plotting and in the plot preview, not on the screen."
            )));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{LayoutId, PlotSettings};

    fn draft(table: &str, on: bool) -> PageDraft {
        let mut plot = PlotSettings::for_layout(297.0, 210.0);
        plot.style_sheet = table.into();
        let mut draft = PageDraft {
            space: loricad_core::plot::PlotSpace::Layout(LayoutId(1)),
            name: "A".into(),
            width: 297.0,
            height: 210.0,
            plot,
            kept_scale: (1.0, 1.0),
            own_scale: false,
        };
        set_flag(&mut draft, flags::PLOT_PLOT_STYLES, on);
        draft
    }

    #[test]
    fn choosing_a_table_applies_it_and_none_leaves_the_option() {
        let mut d = draft("", false);
        choose(&mut d, StyleTable::Monochrome.file_name());
        assert_eq!(d.plot.style_sheet, "monochrome.ctb");
        assert_eq!(StyleTable::in_use(&d.plot), StyleTable::Monochrome);
        let mut d = draft("bureau.ctb", false);
        choose(&mut d, StyleTable::None.file_name());
        assert_eq!(d.plot.style_sheet, "");
        assert!(!has_flag(&d, flags::PLOT_PLOT_STYLES));
    }

    #[test]
    fn a_table_that_does_nothing_says_why() {
        assert_eq!(remark(&draft("", false)), None);
        assert_eq!(remark(&draft("monochrome.ctb", true)), None);
        let off = remark(&draft("monochrome.ctb", false)).unwrap();
        let unknown = remark(&draft("bureau.ctb", true)).unwrap();
        assert!(off != unknown && remark(&draft("bureau.ctb", false)) == Some(off));
    }
}
