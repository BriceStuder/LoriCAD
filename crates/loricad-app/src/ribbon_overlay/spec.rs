//! What `ribbon.toml` says, as data, and what the program may refer to.

use loricad_ui::ribbon::{Control, Item, Ribbon};
use serde::{Deserialize, Serialize};

/// The file's name in the profile folder.
pub const FILE: &str = "ribbon.toml";
pub const FORMAT: u32 = 1;
/// The longest tab, panel or label, and the most tabs, panels in a tab and
/// buttons or controls a file may name.
pub const TITLE_MAX: usize = 24;
pub const TABS_MAX: usize = 16;
pub const PANELS_MAX: usize = 16;
pub const REFS_MAX: usize = 600;

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub format: u32,
    /// Commands (and controls) whose buttons are taken out of the ribbon.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tab: Vec<TabSpec>,
    /// The order of the tabs, by name, built-in or new: the listed ones first
    /// in this order, and any other after the tab that came before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
}

/// A tab that is made, or a built-in tab whose panels the file lays out.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TabSpec {
    pub name: String,
    #[serde(default)]
    pub panel: Vec<PanelSpec>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PanelSpec {
    pub name: String,
    /// The command of the dialog launcher in the title strip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher: Option<ItemRef>,
    /// Buttons in the flyout under the title.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flyout: Vec<ItemRef>,
    #[serde(default)]
    pub column: Vec<ColumnSpec>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ColumnSpec {
    /// A large button.
    Large { item: ItemRef },
    /// A large dropdown: its face runs the item last picked, the first to
    /// begin with. `label` keeps one text on the face.
    Split {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        items: Vec<ItemRef>,
    },
    /// Up to three small buttons.
    Stack { items: Vec<ItemRef> },
    /// Up to three rows of cells.
    Rows { rows: Vec<Vec<CellSpec>> },
    /// A thin line between the columns either side.
    Separator,
    /// A control the app draws (the layer list, a gallery), by id.
    Control { id: String },
}

/// One cell of a row: `"command"` is a labelled button and `"|"` a separator;
/// the other kinds are tables with one key set.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum CellSpec {
    Plain(String),
    Table(Box<CellTable>),
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CellTable {
    /// A button with an icon and a label, when it needs a label or icon of
    /// its own (else the cell is just the command).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub button: Option<ItemRef>,
    /// An icon-only button.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ItemRef>,
    /// A dropdown with a label, and one with an icon alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Vec<ItemRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_split: Option<Vec<ItemRef>>,
    /// A fixed label for `split`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// A control the app draws, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
}

/// A button of the ribbon by command, as `"command"`, or with a label or
/// icon of its own: `{ command = "block.palette", label = "Insert" }`. The
/// icon is the name of a constant of `loricad_ui::icons`, as `MODIFY_SCALE`
/// (the SVG names in `assets/icons` with `-` for `_`, in capitals).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ItemRef {
    Id(String),
    Custom(ItemCustom),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ItemCustom {
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

impl ItemRef {
    pub fn command(&self) -> &str {
        match self {
            ItemRef::Id(id) => id,
            ItemRef::Custom(c) => &c.command,
        }
    }
}

/// The text of a separator cell.
pub const SEPARATOR: &str = "|";

/// What a file may name: the buttons and controls of the ribbons.
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    pub items: Vec<Item>,
    pub controls: Vec<Control>,
}

impl Catalogue {
    /// What `ribbon` declares.
    pub fn of(ribbon: &Ribbon) -> Self {
        Self {
            items: ribbon.items(),
            controls: ribbon.controls(),
        }
    }

    /// What every ribbon of `all` declares.
    pub fn union(all: &[Ribbon]) -> Self {
        let mut found = Catalogue::default();
        for ribbon in all {
            for item in ribbon.items() {
                if found.item(item.command).is_none() {
                    found.items.push(item);
                }
            }
            for control in ribbon.controls() {
                if found.control(control.id).is_none() {
                    found.controls.push(control);
                }
            }
        }
        found
    }

    pub fn item(&self, id: &str) -> Option<Item> {
        self.items.iter().find(|i| i.command == id).copied()
    }

    pub fn control(&self, id: &str) -> Option<Control> {
        self.controls.iter().find(|c| c.id == id).copied()
    }

    pub fn knows(&self, id: &str) -> bool {
        self.item(id).is_some() || self.control(id).is_some()
    }
}

impl File {
    /// Every command and control id the file names, with repeats.
    pub fn refs(&self) -> Vec<&str> {
        let mut found: Vec<&str> = self.hide.iter().map(String::as_str).collect();
        for panel in self.tab.iter().flat_map(|t| &t.panel) {
            found.extend(panel.launcher.iter().map(ItemRef::command));
            found.extend(panel.flyout.iter().map(ItemRef::command));
            for column in &panel.column {
                match column {
                    ColumnSpec::Large { item } => found.push(item.command()),
                    ColumnSpec::Control { id } => found.push(id),
                    ColumnSpec::Split { items, .. } | ColumnSpec::Stack { items } => {
                        found.extend(items.iter().map(ItemRef::command));
                    }
                    ColumnSpec::Rows { rows } => {
                        for cell in rows.iter().flatten() {
                            found.extend(cell.refs());
                        }
                    }
                    ColumnSpec::Separator => {}
                }
            }
        }
        found
    }
}

impl CellSpec {
    /// The ids the cell names (none for a separator).
    pub fn refs(&self) -> Vec<&str> {
        match self {
            CellSpec::Plain(id) if id == SEPARATOR => Vec::new(),
            CellSpec::Plain(id) => vec![id],
            CellSpec::Table(t) => {
                let one = t.button.iter().chain(t.icon.iter()).map(ItemRef::command);
                let lists = t.split.iter().chain(t.icon_split.iter()).flatten();
                one.chain(t.control.iter().map(String::as_str))
                    .chain(lists.map(ItemRef::command))
                    .collect()
            }
        }
    }
}
