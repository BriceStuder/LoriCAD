//! The style lists of the Annotate tab, one in each of its Text, Leaders,
//! Dimensions and Tables panels: each shows the current style, lists those of
//! the drawing by name and makes the one picked current. The icon at the left
//! of a list is a button that opens the manager of those styles.

use eframe::egui::{self, Rect, Sense, Ui};
use loricad_core::{name_order, Document, MLeaderStyleId, TextStyleId};
use loricad_ui::i18n::tr;
use loricad_ui::{icons, menu, Theme};

use crate::ribbon_property_lists::{icon_button, ICON_W};
use crate::ribbon_slots::SlotEdit;
use crate::state::AppState;

pub const TEXT_STYLE_LIST: &str = "style.text";
pub const MLEADER_STYLE_LIST: &str = "style.mleader";
pub const DIM_STYLE_LIST: &str = "style.dimension";
pub const TABLE_STYLE_LIST: &str = "style.table";

/// The style to make current.
#[derive(Clone, Debug, PartialEq)]
pub enum StylePick {
    Text(TextStyleId),
    MLeader(MLeaderStyleId),
    Dim(String),
    Table(String),
}

/// What one of the lists shows.
struct StyleList {
    /// The command that opens the manager, its name and icon.
    manager: (&'static str, &'static str, char),
    /// The styles by name.
    styles: Vec<(String, StylePick)>,
    /// The current one's place in `styles`.
    current: Option<usize>,
}

impl StyleList {
    /// The list of `slot`, or `None` when that is another control.
    fn of(slot: &str, doc: &Document) -> Option<Self> {
        let (manager, mut styles, current): (_, Vec<(String, StylePick)>, _) = match slot {
            TEXT_STYLE_LIST => (
                (
                    "annotate.textstyle",
                    "Text Style",
                    icons::ANNOTATE_TEXTSTYLE,
                ),
                doc.text_styles()
                    .iter()
                    .map(|s| (s.name.clone(), StylePick::Text(s.id)))
                    .collect(),
                StylePick::Text(doc.current_text_style()),
            ),
            MLEADER_STYLE_LIST => (
                (
                    "annotate.mleaderstyle",
                    "Multileader Style",
                    icons::ANNOTATE_MLEADERSTYLE,
                ),
                doc.mleader_styles()
                    .iter()
                    .map(|s| (s.name.clone(), StylePick::MLeader(s.id)))
                    .collect(),
                StylePick::MLeader(doc.current_mleader_style()),
            ),
            DIM_STYLE_LIST => (
                ("dim.style", "Dimension Style", icons::DIM_STYLE),
                doc.dim_styles()
                    .iter()
                    .map(|s| (s.name.clone(), StylePick::Dim(s.name.clone())))
                    .collect(),
                StylePick::Dim(doc.dim_style().name.clone()),
            ),
            TABLE_STYLE_LIST => (
                (
                    "annotate.tablestyle",
                    "Table Style",
                    icons::ANNOTATE_TABLESTYLE,
                ),
                doc.table_styles()
                    .iter()
                    .map(|s| (s.name.clone(), StylePick::Table(s.name.clone())))
                    .collect(),
                StylePick::Table(doc.current_table_style().name.clone()),
            ),
            _ => return None,
        };
        styles.sort_by(|a, b| name_order::compare(&a.0, &b.0));
        let current = styles.iter().position(|(_, pick)| *pick == current);
        Some(Self {
            manager,
            styles,
            current,
        })
    }
}

/// Whether `slot` is one of these lists.
pub(crate) fn is_style_list(slot: &str) -> bool {
    [
        TEXT_STYLE_LIST,
        MLEADER_STYLE_LIST,
        DIM_STYLE_LIST,
        TABLE_STYLE_LIST,
    ]
    .contains(&slot)
}

/// The list of `slot` and the button at its left.
pub(crate) fn show(
    ui: &mut Ui,
    theme: &Theme,
    id: egui::Id,
    slot: &str,
    document: &Document,
) -> Option<SlotEdit> {
    let list = StyleList::of(slot, document)?;
    let (command, name, icon) = list.manager;
    let rect = ui.max_rect();
    let opened = icon_button(ui, theme, id, rect, icon, name);
    let field = Rect::from_min_max(egui::pos2(rect.left() + ICON_W + 2.0, rect.top()), rect.max);
    let response = ui.interact(field, id.with("field"), Sense::click());
    let names: Vec<String> = list.styles.iter().map(|(name, _)| name.clone()).collect();
    let shown = list.current.map_or("", |i| names[i].as_str());
    let cut = menu::paint_combo(ui, theme, field, shown, response.hovered());
    // The style's whole name when the field is too short for it.
    let response = response.on_hover_ui(|ui| {
        ui.label(if cut {
            format!("{}: {shown}", tr(name))
        } else {
            tr(name).into_owned()
        });
    });
    let picked = menu::list_menu(ui, theme, id.with("menu"), &response, &names, list.current);
    if opened {
        return Some(SlotEdit::Command(command));
    }
    let (_, pick) = list.styles.into_iter().nth(picked?)?;
    Some(SlotEdit::Style(pick))
}

impl AppState {
    /// Make a style of the lists the one new objects are made with.
    pub(crate) fn pick_current_style(&mut self, pick: StylePick) {
        match pick {
            StylePick::Text(id) => self.set_current_text_style(id),
            StylePick::MLeader(id) => self.set_current_mleader_style(id),
            StylePick::Dim(name) => self.set_current_dim_style(&name),
            StylePick::Table(name) => self.table_style_set_current(&name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_commands::{SetDimStyles, SetMLeaderStyles, SetTableStyles, SetTextStyles};
    use loricad_core::{DimStyle, MLeaderStyle, TextStyle};

    const LISTS: [&str; 4] = [
        TEXT_STYLE_LIST,
        MLEADER_STYLE_LIST,
        DIM_STYLE_LIST,
        TABLE_STYLE_LIST,
    ];

    /// A drawing with the styles Standard, "Note 10" and "note 2" of each kind.
    fn state() -> AppState {
        let mut state = AppState::new();
        let doc = state.session().document();
        let mut texts = doc.text_styles().to_vec();
        let mut leaders = doc.mleader_styles().to_vec();
        let mut dims = doc.dim_styles().to_vec();
        let mut tables = doc.table_styles().to_vec();
        let (text, leader) = (doc.current_text_style(), doc.current_mleader_style());
        let (dim, table) = (
            doc.dim_style().clone(),
            doc.current_table_style().name.clone(),
        );
        for (id, name) in [(11, "Note 10"), (12, "note 2")] {
            texts.push(TextStyle::new(TextStyleId(id), name));
            leaders.push(MLeaderStyle {
                id: MLeaderStyleId(id),
                name: name.to_owned(),
                ..leaders[0].clone()
            });
            dims.push(DimStyle {
                name: name.to_owned(),
                ..dims[0].clone()
            });
            let mut style = tables[0].clone();
            style.name = name.to_owned();
            tables.push(style);
        }
        state.perform(SetTextStyles::new(texts, text, 13));
        state.perform(SetMLeaderStyles::new("s", leaders, leader, 13, Vec::new()));
        state.perform(SetDimStyles::new("s", dims, dim, Vec::new()));
        state.perform(SetTableStyles::new("s", tables, table));
        state
    }

    fn list(state: &AppState, slot: &str) -> StyleList {
        StyleList::of(slot, state.session().document()).expect("a style list")
    }

    fn current(state: &AppState, slot: &str) -> String {
        let list = list(state, slot);
        list.styles[list.current.expect("a current style")]
            .0
            .clone()
    }

    #[test]
    fn each_list_has_the_styles_by_name_and_a_manager() {
        let state = state();
        let registry = crate::commands::build_registry();
        for slot in LISTS {
            assert!(is_style_list(slot));
            let list = list(&state, slot);
            let names: Vec<&str> = list.styles.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names, ["note 2", "Note 10", "Standard"], "{slot}");
            assert!(registry.get(list.manager.0).is_some(), "{slot}");
        }
        assert!(StyleList::of("layer.list", state.session().document()).is_none());
    }

    #[test]
    fn picking_a_style_makes_it_current_in_one_undo_step() {
        for slot in LISTS {
            let mut state = state();
            assert_eq!(current(&state, slot), "Standard");
            let pick = list(&state, slot).styles[0].1.clone();
            state.apply_slot_edit(SlotEdit::Style(pick));
            assert_eq!(current(&state, slot), "note 2", "{slot}");
            state.undo();
            assert_eq!(current(&state, slot), "Standard", "{slot}");
        }
    }
}
