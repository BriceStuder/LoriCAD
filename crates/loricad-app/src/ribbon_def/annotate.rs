//! The Annotate tab: the Content Manager, then a panel for each kind of
//! annotation (text, leaders, dimensions, tables). Each of those has the list
//! of its styles at the top of its last column (`ribbon_style_lists.rs`) and
//! opens their manager from the arrow in its title.

use loricad_ui::icons;
use loricad_ui::ribbon::{Cell, Column, Item, Panel, Tab};

use crate::ribbon_style_lists::{
    DIM_STYLE_LIST, MLEADER_STYLE_LIST, TABLE_STYLE_LIST, TEXT_STYLE_LIST,
};

/// Width of a list of styles, with its icon.
const STYLE_LIST_W: f32 = 160.0;

fn style_list(id: &'static str) -> Vec<Cell> {
    vec![Cell::Slot {
        id,
        width: STYLE_LIST_W,
    }]
}

pub(super) fn annotate() -> Tab {
    Tab {
        title: "Annotate",
        panels: vec![content(), text(), leaders(), dimensions(), tables()],
        contextual: false,
        // The dimensions stay in reach the longest.
        collapse_first: vec!["Tables", "Leaders", "panel: Text"],
    }
}

fn content() -> Panel {
    Panel {
        title: "Content",
        columns: vec![Column::Large(Item::new(
            "block.content_manager",
            "Content Manager",
            icons::BLOCK_LIBRARY,
        ))],
        ..Default::default()
    }
}

fn text() -> Panel {
    Panel {
        title: "panel: Text",
        launcher: Some(Item::new(
            "annotate.textstyle",
            "Text Style",
            icons::ANNOTATE_TEXTSTYLE,
        )),
        columns: vec![
            Column::Large(Item::new(
                "annotate.mtext",
                "Multiline Text",
                icons::ANNOTATE_MTEXT,
            )),
            Column::Stack(vec![
                Item::new("annotate.text", "Single Line Text", icons::ANNOTATE_TEXT),
                Item::new("annotate.spell", "Check Spelling", icons::ANNOTATE_SPELL),
            ]),
            Column::Rows(vec![
                style_list(TEXT_STYLE_LIST),
                vec![Cell::Button(Item::new(
                    "annotate.find",
                    "Find and Replace",
                    icons::CONTEXT_FIND,
                ))],
            ]),
        ],
        ..Default::default()
    }
}

fn leaders() -> Panel {
    Panel {
        title: "Leaders",
        launcher: Some(Item::new(
            "annotate.mleaderstyle",
            "Multileader Style",
            icons::ANNOTATE_MLEADERSTYLE,
        )),
        columns: vec![
            Column::Large(Item::new(
                "annotate.mleader",
                "Multileader",
                icons::ANNOTATE_MLEADER,
            )),
            Column::Rows(vec![
                style_list(MLEADER_STYLE_LIST),
                vec![Cell::Button(Item::new(
                    "annotate.leader",
                    "Leader",
                    icons::ANNOTATE_LEADER,
                ))],
            ]),
        ],
        ..Default::default()
    }
}

fn dimensions() -> Panel {
    Panel {
        title: "Dimensions",
        launcher: Some(Item::new("dim.style", "Dimension Style", icons::DIM_STYLE)),
        columns: vec![
            Column::Large(Item::new("dim.linear", "Linear", icons::DIM_LINEAR)),
            Column::Stack(vec![
                Item::new("dim.aligned", "Aligned", icons::DIM_ALIGNED),
                Item::new("dim.angular", "Angular", icons::DIM_ANGULAR),
            ]),
            Column::Stack(vec![
                Item::new("dim.radius", "Radius", icons::DIM_RADIUS),
                Item::new("dim.diameter", "Diameter", icons::DIM_DIAMETER),
                Item::new("dim.arc", "Arc Length", icons::DIM_ARC),
            ]),
            Column::Stack(vec![
                Item::new("dim.jogged", "Jogged", icons::DIM_JOGGED),
                Item::new("dim.ordinate", "Ordinate", icons::DIM_ORDINATE),
                Item::new("dim.centre", "Center Mark", icons::DIM_CENTRE),
            ]),
            Column::Stack(vec![
                Item::new("dim.baseline", "Baseline", icons::DIM_BASELINE),
                Item::new("dim.continue", "Continue", icons::DIM_CONTINUE),
                Item::new("dim.space", "Space", icons::DIM_SPACE),
            ]),
            Column::Stack(vec![
                Item::new("dim.edit", "Edit", icons::DIM_EDIT),
                Item::new("dim.textedit", "Text Edit", icons::DIM_TEXTEDIT),
                Item::new("dim.jogline", "Jog Line", icons::DIM_JOGLINE),
            ]),
            Column::Rows(vec![
                style_list(DIM_STYLE_LIST),
                vec![Cell::Button(Item::new(
                    "dim.reassociate",
                    "Reassociate",
                    icons::DIM_REASSOCIATE,
                ))],
                vec![Cell::Button(Item::new(
                    "dim.disassociate",
                    "Disassociate",
                    icons::DIM_DISASSOCIATE,
                ))],
            ]),
        ],
        ..Default::default()
    }
}

fn tables() -> Panel {
    let icon = |command, label, icon| Cell::Icon(Item::new(command, label, icon));
    Panel {
        title: "Tables",
        launcher: Some(Item::new(
            "annotate.tablestyle",
            "Table Style",
            icons::ANNOTATE_TABLESTYLE,
        )),
        columns: vec![
            Column::Large(Item::new("annotate.table", "Table", icons::ANNOTATE_TABLE)),
            Column::Rows(vec![
                style_list(TABLE_STYLE_LIST),
                vec![Cell::Button(Item::new(
                    "annotate.tableedit",
                    "Edit Cell",
                    icons::ANNOTATE_TABLE_EDIT,
                ))],
                vec![
                    icon(
                        "annotate.tablerow",
                        "Insert or Delete a Row",
                        icons::ANNOTATE_TABLE_ROW,
                    ),
                    icon(
                        "annotate.tablecolumn",
                        "Insert or Delete a Column",
                        icons::ANNOTATE_TABLE_COLUMN,
                    ),
                    icon(
                        "annotate.tablemerge",
                        "Merge Cells",
                        icons::ANNOTATE_TABLE_MERGE,
                    ),
                    icon(
                        "annotate.tableunmerge",
                        "Unmerge Cells",
                        icons::ANNOTATE_TABLE_UNMERGE,
                    ),
                ],
            ]),
        ],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_with_the_content_manager_and_every_button_runs_a_command() {
        let registry = crate::commands::build_registry();
        let tab = annotate();
        assert!(matches!(
            &tab.panels[0].columns[0],
            Column::Large(item) if item.command == "block.content_manager"
        ));
        for id in super::super::commands(&tab) {
            assert!(registry.get(id).is_some(), "{id}");
        }
        for name in &tab.collapse_first {
            assert!(tab.panels.iter().any(|p| p.title == *name), "{name}");
        }
    }

    #[test]
    fn each_kind_of_annotation_has_its_list_of_styles_and_their_manager() {
        for panel in &annotate().panels[1..] {
            assert!(panel.launcher.is_some(), "{}", panel.title);
            let Some(Column::Rows(rows)) = panel.columns.last() else {
                panic!("{}: the list is in the last column", panel.title)
            };
            let Cell::Slot { id, .. } = rows[0][0] else {
                panic!("{}: a list of styles", panel.title)
            };
            assert!(crate::ribbon_style_lists::is_style_list(id));
        }
    }
}
