//! The user's ribbon, read from `ribbon.toml` in the profile folder (see
//! "Ribbon" in docs/ARCHITECTURE.md).
//!
//! The file describes tabs, panels and what is in them, the way the ribbon is
//! drawn:
//!
//! ```toml
//! format = 1
//! hide = ["annotate.leader"]        # buttons and controls taken out everywhere
//! order = ["Home", "Manage"]       # tabs in this order, any other after the one before it
//!
//! [[tab]]
//! name = "Annotate"                 # a built-in tab, laid out as the file says; or a new tab
//!
//!   [[tab.panel]]
//!   name = "panel: Text"
//!   launcher = "annotate.textstyle" # the dialog launcher in the title strip
//!   flyout = ["annotate.find"]      # the items under the title
//!
//!     [[tab.panel.column]]
//!     kind = "large"                # large | split | stack | rows | separator | control
//!     item = "annotate.mtext"
//!
//!     [[tab.panel.column]]
//!     kind = "rows"                 # cells: "command", "|" (separator), or a table:
//!     rows = [["annotate.text"], [{ icon = "layer.freeze" }, "|", { control = "layer_list" }]]
//! ```
//!
//! A tab the file does not name stays as built. For a built-in tab it does
//! name, the file is the layout; buttons and controls that a newer release
//! has and the file neither names nor hides are put back in their original
//! panel (or a panel called "New"), so a laid-out tab still gets what a
//! release adds (`merge.rs`).
//!
//! The file can only use buttons and controls the ribbon has, by id, and
//! whatever it asks goes through `Ribbon::fitted` like the built-in tabs: it
//! can never make the ribbon taller or wider than a window can hold. A mistake
//! (an id that does not exist, a row too long, a bad file) is listed in the
//! command line at start-up, while the rest of the file still applies. A file
//! that cannot be read at all, or would leave no tab, leaves the built-in ribbon.

use std::collections::HashSet;
use std::path::Path;

use loricad_ui::ribbon::{Panel, Ribbon, Tab};

mod build;
mod check;
mod draft;
mod merge;
mod spec;
#[cfg(test)]
mod tests;

pub use draft::{Clip, ColumnView, Draft, Kind, NewColumn, Node, PanelView, Props, Refused};
pub use spec::Catalogue;
pub use spec::FILE;
use spec::{File, FORMAT};

/// The panel the new buttons of a release go in when the file's tab has no
/// panel of the built-in one's name.
const NEW_PANEL: &str = "New";

/// The overlay the ribbon is built with, and whether it changed since the
/// ribbon last was.
#[derive(Debug, Default)]
pub struct Live {
    overlay: Overlay,
    changed: bool,
}

impl Live {
    /// The overlay in the profile folder, its problems said in the command line.
    pub fn load_saying(cmdline: &mut crate::cmdline::CommandLine) -> Live {
        Live {
            overlay: Overlay::load_saying(cmdline),
            changed: false,
        }
    }

    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    pub fn apply(&self, ribbon: Ribbon) -> Ribbon {
        self.overlay.apply(ribbon)
    }

    /// Use `overlay` from now on; the ribbon is to be built again.
    pub fn set(&mut self, overlay: Overlay) {
        self.overlay = overlay;
        self.changed = true;
    }

    /// Whether the overlay was set since this was last asked.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }
}

/// What the file asks for, checked.
#[derive(Clone, Debug, Default)]
pub struct Overlay {
    file: File,
    names: build::Names,
}

impl Overlay {
    /// The overlay in the profile folder, its problems said in the command line.
    pub fn load_saying(cmdline: &mut crate::cmdline::CommandLine) -> Overlay {
        let (overlay, problems) = Overlay::load(crate::profile::app_data().as_deref());
        for problem in problems {
            cmdline.say(problem);
        }
        overlay
    }

    /// The overlay in `dir`'s `ribbon.toml` and what is wrong with it. No
    /// folder or no file is no overlay and no problem.
    pub fn load(dir: Option<&Path>) -> (Overlay, Vec<String>) {
        let Some(path) = dir.map(|d| d.join(FILE)) else {
            return Default::default();
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Default::default(),
            Err(e) => return (Overlay::default(), vec![format!("{FILE}: {e}")]),
        };
        let (overlay, mut problems) = Overlay::parse(&text, &crate::ribbon_def::catalogue());
        let built = overlay.apply_unfitted(crate::ribbon_def::declared_all());
        problems.extend(built.problems());
        if built.tabs.iter().all(|t| t.contextual) {
            problems.push(format!("{FILE}: it would leave no tab, so it is not used"));
        }
        (overlay, problems)
    }

    /// Read `text`; `cat` is what the file may name.
    pub fn parse(text: &str, cat: &Catalogue) -> (Overlay, Vec<String>) {
        let mut file: File = match toml::from_str(text) {
            Ok(file) => file,
            Err(e) => {
                let why = e.message().to_owned();
                return (Overlay::default(), vec![format!("{FILE}: {why}")]);
            }
        };
        if file.format != FORMAT {
            let found = file.format;
            let line = format!("{FILE}: format {found} is not one this version reads ({FORMAT})");
            return (Overlay::default(), vec![line]);
        }
        let mut problems = Vec::new();
        check::sanitize(&mut file, cat, &mut problems);
        let overlay = Overlay {
            file,
            names: Default::default(),
        };
        (overlay, problems)
    }

    /// `ribbon` with the overlay in it, fitted.
    pub fn apply(&self, ribbon: Ribbon) -> Ribbon {
        if self.file.hide.is_empty() && self.file.tab.is_empty() && self.file.order.is_empty() {
            return ribbon;
        }
        let built = self.apply_unfitted(ribbon.clone()).fitted();
        if built.tabs.iter().all(|t| t.contextual) {
            return ribbon;
        }
        built
    }

    fn apply_unfitted(&self, mut ribbon: Ribbon) -> Ribbon {
        let cat = Catalogue::of(&ribbon);
        let mentioned: HashSet<&str> = self.file.refs().into_iter().collect();
        for spec in &self.file.tab {
            let present = ribbon.tabs.iter().any(|t| t.title == spec.name);
            if !present && crate::ribbon_def::is_contextual_title(&spec.name) {
                // A contextual tab of another context: not in this ribbon.
                continue;
            }
            let mut panels: Vec<Panel> = spec
                .panel
                .iter()
                .map(|p| build::panel(p, &cat, &self.names))
                .collect();
            let built_in = ribbon.tabs.iter().position(|t| t.title == spec.name);
            let Some(at) = built_in else {
                let end = ribbon.tabs.iter().position(|t| t.contextual);
                let at = end.unwrap_or(ribbon.tabs.len());
                let title = self.names.get(&spec.name);
                ribbon.tabs.insert(
                    at,
                    Tab {
                        title,
                        panels,
                        contextual: false,
                        collapse_first: Vec::new(),
                    },
                );
                continue;
            };
            let original = std::mem::take(&mut ribbon.tabs[at].panels);
            for new in merge::new_in(&original, &mentioned) {
                self.place_new(&mut panels, new);
            }
            ribbon.tabs[at].panels = panels;
        }
        self.reorder(&mut ribbon);
        let hidden: HashSet<&str> = self.file.hide.iter().map(String::as_str).collect();
        ribbon.remove_commands(&|id| hidden.contains(id));
        ribbon
    }

    /// The tabs in the order the file gives. The tabs it lists come in its
    /// order, the others each after the tab that came before it; the
    /// contextual tabs stay where they are.
    fn reorder(&self, ribbon: &mut Ribbon) {
        if self.file.order.is_empty() {
            return;
        }
        let slots: Vec<usize> = (0..ribbon.tabs.len())
            .filter(|&i| !ribbon.tabs[i].contextual)
            .collect();
        let current: Vec<Tab> = slots.iter().map(|&i| ribbon.tabs[i].clone()).collect();
        let listed = |title: &str| self.file.order.iter().any(|name| name == title);
        let mut result: Vec<Tab> = Vec::new();
        for name in &self.file.order {
            let found = current.iter().find(|t| t.title == name);
            result.extend(found.cloned());
        }
        let mut before: Option<&str> = None;
        for tab in &current {
            if !listed(tab.title) {
                let after = before.and_then(|b| result.iter().position(|t| t.title == b));
                result.insert(after.map_or(0, |i| i + 1), tab.clone());
            }
            before = Some(tab.title);
        }
        for (slot, tab) in slots.into_iter().zip(result) {
            ribbon.tabs[slot] = tab;
        }
    }

    /// Put what is new in a built-in panel in the panel of that name, or in
    /// the panel for new things.
    fn place_new(&self, panels: &mut Vec<Panel>, new: merge::New) {
        let named = |title: &str| panels.iter().position(|p| p.title == title);
        let at = match named(new.title).or_else(|| named(NEW_PANEL)) {
            Some(at) => at,
            None => {
                let title = self.names.get(NEW_PANEL);
                panels.push(Panel {
                    title,
                    ..Default::default()
                });
                panels.len() - 1
            }
        };
        panels[at].columns.extend(new.columns);
        panels[at].extra.extend(new.flyout);
    }
}
