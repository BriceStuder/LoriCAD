//! The draft the Customize Ribbon dialog edits: the tabs of the usual ribbon
//! as the file would say them, a tree of tabs, panels, columns, rows and
//! cells that can be changed and written back as `ribbon.toml`.
//!
//! The draft always holds every tab, built-in or the user's, as the ribbon
//! would be drawn. [`Draft::to_file`] writes down only what differs from the
//! built-in ribbon, and works out `hide` from what the tree no longer names,
//! so what a later release adds still reaches a tab that was laid out.

use std::collections::HashSet;

use loricad_ui::ribbon::{Ribbon, Tab};

use super::spec::{Catalogue, ColumnSpec, File, PanelSpec, TabSpec, FORMAT};
use super::{build, Overlay};

mod add;
mod clip;
mod describe;
mod drag;
mod edit;
mod node;
mod props;
mod size;
mod slot;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_context;
#[cfg(test)]
mod tests_drag;
#[cfg(test)]
mod tests_more;
#[cfg(test)]
mod tests_slot;

pub use clip::Clip;
pub use describe::{ColumnView, PanelView};
pub use node::{NewColumn, Node, Refused};
pub use props::{Kind, Props};

#[derive(Clone, Debug)]
pub struct Draft {
    /// Every tab of the ribbon, in order: the built-in ones first, the
    /// contextual ones last.
    pub tabs: Vec<TabSpec>,
    /// The built-in tabs as built, to compare with and to restore.
    builtin: Vec<TabSpec>,
    /// What a button of the ribbon is called and looks like.
    pub cat: Catalogue,
    /// The file's `hide` entries for buttons that are not in the usual ribbon.
    kept_hide: Vec<String>,
    /// What the file said when the draft was made.
    start: File,
}

impl Draft {
    /// The draft of what `overlay` makes of `declared`, the usual ribbon unfitted.
    pub fn new(overlay: &Overlay, declared: &Ribbon) -> Draft {
        let cat = Catalogue::of(declared);
        let spec = |t: &Tab| TabSpec {
            name: t.title.to_owned(),
            panel: t.panels.iter().map(|p| build::spec_of(p, &cat)).collect(),
        };
        let shown = |ribbon: &Ribbon| -> Vec<TabSpec> {
            let all = ribbon.tabs.iter();
            all.map(spec).collect()
        };
        let builtin = shown(declared);
        let tabs = shown(&overlay.apply_unfitted(declared.clone()));
        let named = names_in(&builtin);
        let kept_hide = overlay
            .file
            .hide
            .iter()
            .filter(|id| !named.contains(*id))
            .cloned()
            .collect();
        let mut draft = Draft {
            tabs,
            builtin,
            cat,
            kept_hide,
            start: File::default(),
        };
        draft.start = draft.to_file();
        draft
    }

    /// The tab is a contextual one: only there in its context, last, and
    /// neither moved, copied nor taken out.
    pub fn is_contextual(&self, name: &str) -> bool {
        crate::ribbon_def::is_contextual_title(name)
    }

    /// Where the contextual tabs start: after the last of the others.
    pub(super) fn context_start(&self) -> usize {
        let first = self.tabs.iter().position(|t| self.is_contextual(&t.name));
        first.unwrap_or(self.tabs.len())
    }

    /// The tab is one of the built-in ones.
    pub fn is_built_in(&self, name: &str) -> bool {
        self.builtin.iter().any(|t| t.name == name)
    }

    /// The draft is the built-in ribbon.
    pub fn is_default(&self) -> bool {
        self.to_file().tab.is_empty() && self.to_file().hide.is_empty()
    }

    /// The draft differs from what the file said when it was made.
    pub fn is_changed(&self) -> bool {
        self.to_file() != self.start
    }

    /// Go back to the built-in ribbon.
    pub fn reset(&mut self) {
        self.tabs = self.builtin.clone();
    }

    /// The file that makes the draft's ribbon.
    pub fn to_file(&self) -> File {
        let working: Vec<TabSpec> = self.tabs.iter().map(cleaned).collect();
        let built: Vec<TabSpec> = self.builtin.iter().map(cleaned).collect();
        let original = |name: &str| built.iter().find(|b| b.name == name);
        // What a tab that changed no longer names: a tab left as built, that
        // names it, has to be written too, or the file would not name it.
        let mut dropped: HashSet<String> = HashSet::new();
        for b in &built {
            let now = working.iter().find(|t| t.name == b.name);
            if now == Some(b) {
                continue;
            }
            let now_ids = now.map(|t| names_in(std::slice::from_ref(t)));
            for id in names_in(std::slice::from_ref(b)) {
                if now_ids.as_ref().is_none_or(|ids| !ids.contains(&id)) {
                    dropped.insert(id);
                }
            }
        }
        let mut tab: Vec<TabSpec> = Vec::new();
        for t in &working {
            let same = original(&t.name) == Some(t);
            if !same || !names_in(std::slice::from_ref(t)).is_disjoint(&dropped) {
                tab.push(t.clone());
            }
        }
        // A built-in tab taken out is a tab of no panels; what it held is hidden.
        for b in &built {
            if !working.iter().any(|t| t.name == b.name) {
                tab.push(TabSpec {
                    name: b.name.clone(),
                    panel: Vec::new(),
                });
            }
        }
        let mentioned = names_in(&working);
        let mut hide = self.kept_hide.clone();
        let every = names_in(&built);
        hide.extend(every.difference(&mentioned).cloned());
        hide.sort();
        hide.dedup();
        File {
            format: FORMAT,
            hide,
            tab,
            order: self.order(),
        }
    }

    /// The order of the tabs the file has to say: none when it is the one
    /// the ribbon has, the built-in tabs in their order, then the user's.
    fn order(&self) -> Vec<String> {
        let usual = self.tabs.iter().filter(|t| !self.is_contextual(&t.name));
        let names: Vec<String> = usual.map(|t| t.name.clone()).collect();
        let built = self.builtin.iter().filter(|b| names.contains(&b.name));
        let mut natural: Vec<String> = built.map(|b| b.name.clone()).collect();
        natural.extend(names.iter().filter(|n| !self.is_built_in(n)).cloned());
        if names == natural {
            Vec::new()
        } else {
            names
        }
    }

    /// The text of the file, and what is wrong with it as the program reads
    /// it back (nothing, when it is fit to save).
    pub fn text(&self, cat: &Catalogue) -> (String, Vec<String>) {
        let file = self.to_file();
        let body = toml::to_string(&file).unwrap_or_default();
        let text = format!("{HEADER}{body}");
        let (_, problems) = Overlay::parse(&text, cat);
        (text, problems)
    }
}

const HEADER: &str = "# The ribbon, written by Customize Ribbon (RIBBONEDIT).\n\
# Edits made by hand are kept until it is saved again.\n";

/// Every id the tabs name.
fn names_in(tabs: &[TabSpec]) -> HashSet<String> {
    let file = File {
        format: FORMAT,
        hide: Vec::new(),
        tab: tabs.to_vec(),
        order: Vec::new(),
    };
    file.refs().into_iter().map(str::to_owned).collect()
}

/// The tab without what the ribbon would leave out anyway: columns and rows
/// with nothing in them.
fn cleaned(tab: &TabSpec) -> TabSpec {
    let mut tab = tab.clone();
    for panel in &mut tab.panel {
        prune(panel);
    }
    tab
}

fn prune(panel: &mut PanelSpec) {
    panel.column.retain_mut(|column| match column {
        ColumnSpec::Stack { items } | ColumnSpec::Split { items, .. } => !items.is_empty(),
        ColumnSpec::Rows { rows } => {
            rows.retain(|row| !row.is_empty());
            !rows.is_empty()
        }
        _ => true,
    });
}
