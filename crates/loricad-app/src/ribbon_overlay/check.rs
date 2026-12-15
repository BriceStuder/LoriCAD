//! Reading `ribbon.toml` as the program may use it: what it names must
//! exist, and what is wrong with it is said, not obeyed.

use loricad_ui::icons;

use super::spec::{
    Catalogue, CellSpec, ColumnSpec, File, ItemRef, PanelSpec, TabSpec, FILE, PANELS_MAX, REFS_MAX,
    SEPARATOR, TABS_MAX, TITLE_MAX,
};

fn too_long(text: &str) -> bool {
    text.trim().is_empty() || text.trim().chars().count() > TITLE_MAX
}

/// What is said about a file, and what it may name.
struct Say<'a> {
    problems: &'a mut Vec<String>,
    cat: &'a Catalogue,
}

impl Say<'_> {
    fn line(&mut self, what: String) {
        self.problems.push(format!("{FILE}: {what}"));
    }

    fn knows(&mut self, id: &str) -> bool {
        let ok = self.cat.knows(id);
        if !ok {
            self.line(format!("no button or control for \"{id}\""));
        }
        ok
    }

    /// Whether the button is one the ribbon has; its label and icon, if it
    /// has them, are dropped when they are not usable.
    fn item(&mut self, item: &mut ItemRef) -> bool {
        if !self.knows(item.command()) {
            return false;
        }
        if let ItemRef::Custom(c) = item {
            if c.label.as_deref().is_some_and(too_long) {
                self.line(format!("a label is at most {TITLE_MAX} characters"));
                c.label = None;
            }
            if c.icon
                .as_deref()
                .is_some_and(|n| !icons::ALL.iter().any(|(k, _)| *k == n))
            {
                self.line(format!(
                    "no icon called \"{}\"",
                    c.icon.as_deref().unwrap_or_default()
                ));
                c.icon = None;
            }
        }
        true
    }

    fn items(&mut self, items: &mut Vec<ItemRef>) {
        items.retain_mut(|i| self.item(i));
    }

    fn label(&mut self, label: &mut Option<String>) {
        if label.as_deref().is_some_and(too_long) {
            self.line(format!("a label is at most {TITLE_MAX} characters"));
            *label = None;
        }
    }
}

/// Take out of `file` what the ribbon cannot show, with a line for each.
pub fn sanitize(file: &mut File, cat: &Catalogue, problems: &mut Vec<String>) {
    let mut say = Say { problems, cat };
    file.hide.retain(|id| say.knows(id));
    let mut seen: Vec<String> = Vec::new();
    let mut named: Vec<String> = Vec::new();
    let order = std::mem::take(&mut file.order);
    for name in order {
        if too_long(&name) {
            say.line(format!(
                "a tab in order needs a name of 1 to {TITLE_MAX} characters"
            ));
        } else if !named.contains(&name) {
            named.push(name);
        }
    }
    named.truncate(TABS_MAX * 2);
    file.order = named;
    let mut tabs = std::mem::take(&mut file.tab);
    tabs.retain_mut(|tab| {
        if too_long(&tab.name) {
            say.line(format!("a tab needs a name of 1 to {TITLE_MAX} characters"));
            return false;
        }
        if seen.contains(&tab.name) {
            say.line(format!("the tab \"{}\" is there twice", tab.name));
            return false;
        }
        seen.push(tab.name.clone());
        sanitize_tab(tab, &mut say);
        true
    });
    if tabs.len() > TABS_MAX {
        say.line(format!("at most {TABS_MAX} tabs"));
        tabs.truncate(TABS_MAX);
    }
    file.tab = tabs;
    if file.refs().len() > REFS_MAX {
        say.line(format!(
            "more than {REFS_MAX} buttons are named: none is used"
        ));
        *file = File {
            format: file.format,
            ..Default::default()
        };
    }
}

fn sanitize_tab(tab: &mut TabSpec, say: &mut Say) {
    let name = tab.name.clone();
    tab.panel.retain(|p| {
        let bad = too_long(&p.name);
        if bad {
            say.line(format!(
                "a panel in \"{name}\" needs a name of 1 to {TITLE_MAX} characters"
            ));
        }
        !bad
    });
    if tab.panel.len() > PANELS_MAX {
        say.line(format!("at most {PANELS_MAX} panels in a tab"));
        tab.panel.truncate(PANELS_MAX);
    }
    for panel in &mut tab.panel {
        sanitize_panel(panel, say);
    }
}

fn sanitize_panel(panel: &mut PanelSpec, say: &mut Say) {
    if let Some(launcher) = &mut panel.launcher {
        if !say.item(launcher) {
            panel.launcher = None;
        }
    }
    say.items(&mut panel.flyout);
    panel.column.retain_mut(|column| match column {
        ColumnSpec::Large { item } => say.item(item),
        ColumnSpec::Control { id } => say.knows(id),
        ColumnSpec::Separator => true,
        ColumnSpec::Stack { items } => {
            say.items(items);
            !items.is_empty()
        }
        ColumnSpec::Split { label, items } => {
            say.items(items);
            say.label(label);
            !items.is_empty()
        }
        ColumnSpec::Rows { rows } => {
            for row in rows.iter_mut() {
                row.retain_mut(|cell| sanitize_cell(cell, say));
            }
            rows.retain(|row| !row.is_empty());
            !rows.is_empty()
        }
    });
}

fn sanitize_cell(cell: &mut CellSpec, say: &mut Say) -> bool {
    let table = match cell {
        CellSpec::Plain(id) => return id == SEPARATOR || say.knows(id),
        CellSpec::Table(table) => table,
    };
    let set = [
        table.button.is_some(),
        table.icon.is_some(),
        table.split.is_some(),
        table.icon_split.is_some(),
        table.control.is_some(),
    ];
    if set.iter().filter(|s| **s).count() != 1 {
        say.line("a cell sets one of button, icon, split, icon_split and control".to_owned());
        return false;
    }
    say.label(&mut table.label);
    for list in [&mut table.split, &mut table.icon_split]
        .into_iter()
        .flatten()
    {
        say.items(list);
    }
    let empty = |l: &Option<Vec<ItemRef>>| l.as_ref().is_some_and(Vec::is_empty);
    if empty(&table.split) || empty(&table.icon_split) {
        return false;
    }
    let single = table.button.iter_mut().chain(table.icon.iter_mut());
    let mut items_ok = true;
    for item in single {
        items_ok &= say.item(item);
    }
    let control_ok = table.control.as_deref().is_none_or(|id| say.knows(id));
    items_ok && control_ok
}
