//! The draft as text for the tree of the dialog: names the way the ribbon
//! shows them, in the language of the program.

use loricad_ui::i18n::tr_in;
use rust_i18n::t;

use super::{ColumnSpec, Draft};
use crate::ribbon_overlay::spec::{CellSpec, ItemRef, SEPARATOR};

pub struct TabView {
    pub name: String,
    pub panels: Vec<PanelView>,
}

pub struct PanelView {
    pub name: String,
    pub launcher: Option<String>,
    pub flyout: Vec<String>,
    pub columns: Vec<ColumnView>,
}

pub enum ColumnView {
    /// A column that is one thing: a large button, a separator, a control.
    Leaf(String),
    /// A stack or dropdown, and its buttons.
    Items(String, Vec<String>),
    /// Rows of cells.
    Rows(Vec<Vec<String>>),
}

impl Draft {
    pub fn outline(&self) -> Vec<TabView> {
        let panel = |p: &super::PanelSpec| PanelView {
            name: tr_in(&p.name).into_owned(),
            launcher: p.launcher.as_ref().map(|i| self.item_text(i)),
            flyout: p.flyout.iter().map(|i| self.item_text(i)).collect(),
            columns: p.column.iter().map(|c| self.column_view(c)).collect(),
        };
        let tab = |t: &super::TabSpec| TabView {
            name: if self.is_built_in(&t.name) {
                tr_in(&t.name).into_owned()
            } else {
                t.name.clone()
            },
            panels: t.panel.iter().map(panel).collect(),
        };
        self.tabs.iter().map(tab).collect()
    }

    /// What a button is called: its own label, else the ribbon's.
    fn item_text(&self, item: &ItemRef) -> String {
        if let ItemRef::Custom(c) = item {
            if let Some(label) = &c.label {
                return tr_in(label).into_owned();
            }
        }
        match self.cat.item(item.command()) {
            Some(found) => tr_in(found.label).into_owned(),
            None => item.command().to_owned(),
        }
    }

    fn items_text(&self, items: &[ItemRef]) -> Vec<String> {
        items.iter().map(|i| self.item_text(i)).collect()
    }

    fn column_view(&self, column: &ColumnSpec) -> ColumnView {
        match column {
            ColumnSpec::Large { item } => {
                ColumnView::Leaf(format!("{}: {}", t!("Large"), self.item_text(item)))
            }
            ColumnSpec::Separator => ColumnView::Leaf(t!("Separator").into()),
            ColumnSpec::Control { id } => ColumnView::Leaf(format!("{}: {id}", t!("Control"))),
            ColumnSpec::Stack { items } => {
                ColumnView::Items(t!("Stack").into(), self.items_text(items))
            }
            ColumnSpec::Split { label, items } => {
                let name = label
                    .clone()
                    .or_else(|| self.items_text(items).first().cloned());
                let head = format!("{}: {}", t!("Dropdown"), name.unwrap_or_default());
                ColumnView::Items(head, self.items_text(items))
            }
            ColumnSpec::Rows { rows } => ColumnView::Rows(
                rows.iter()
                    .map(|row| row.iter().map(|c| self.cell_text(c)).collect())
                    .collect(),
            ),
        }
    }

    fn cell_text(&self, cell: &CellSpec) -> String {
        let table = match cell {
            CellSpec::Plain(id) if id == SEPARATOR => return t!("Separator").into(),
            CellSpec::Plain(id) => return self.item_text(&ItemRef::Id(id.clone())),
            CellSpec::Table(table) => table,
        };
        if let Some(button) = &table.button {
            return self.item_text(button);
        }
        if let Some(icon) = &table.icon {
            return format!("{} ({})", self.item_text(icon), t!("icon only"));
        }
        if let Some(control) = &table.control {
            return format!("{}: {control}", t!("Control"));
        }
        let (items, label) = match (&table.split, &table.icon_split) {
            (Some(items), _) | (_, Some(items)) => (items, &table.label),
            _ => return String::new(),
        };
        let first = items.first().map(|i| self.item_text(i));
        let name = label.clone().or(first).unwrap_or_default();
        format!("{}: {name}", t!("Dropdown"))
    }
}
