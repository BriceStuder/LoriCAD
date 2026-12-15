//! What the Customize Ribbon dialog does to its draft when asked by the
//! tree, the toolbar or the keys.

use rust_i18n::t;

use super::tree::{Renaming, Request, Verb};
use super::Editor;
use crate::ribbon_overlay::{Node, Refused};

impl Editor {
    pub(super) fn apply(&mut self, request: Request) {
        self.refused = None;
        self.problems.clear();
        let (node, verb) = match request {
            Request::Select(node) => {
                self.selected = Some(node);
                return;
            }
            Request::Move(from, to) => {
                match self.draft.move_to(from, to) {
                    Ok(at) => self.selected = Some(at),
                    Err(why) => self.refused = Some(why),
                }
                return;
            }
            Request::MoveTo(from, slot) => {
                match self.draft.move_to_slot(from, slot) {
                    Ok(at) => self.selected = Some(at),
                    Err(why) => self.refused = Some(why),
                }
                return;
            }
            Request::AddAt(id, slot) => {
                match self.draft.add_at(&id, slot) {
                    Ok(at) => self.selected = Some(at),
                    Err(why) => self.refused = Some(why),
                }
                return;
            }
            Request::Add(id, to) => {
                match self.draft.add_command(to, &id) {
                    Ok(at) => self.selected = Some(at),
                    Err(why) => self.refused = Some(why),
                }
                return;
            }
            Request::Do(node, verb) => (node, verb),
        };
        self.selected = Some(node);
        let result: Result<Option<Node>, Refused> = match verb {
            Verb::Delete => Ok(self.draft.delete(node)),
            Verb::Duplicate => self.draft.duplicate(node).map(Some),
            Verb::Up => Ok(self.draft.shift(node, false)),
            Verb::Down => Ok(self.draft.shift(node, true)),
            Verb::Copy => {
                self.clip = self.draft.copy(node);
                Ok(Some(node))
            }
            Verb::Cut => {
                self.clip = self.draft.copy(node);
                Ok(self.clip.as_ref().and_then(|_| self.draft.delete(node)))
            }
            Verb::Paste => match self.clip.clone() {
                Some(clip) => self.draft.paste(&clip, node).map(Some),
                None => Ok(Some(node)),
            },
            Verb::Rename => {
                let name = match &self.renaming {
                    Some((at, typed, true)) if *at == node => Some(typed.clone()),
                    _ => None,
                };
                match name {
                    Some(name) => {
                        self.renaming = None;
                        self.draft.rename(node, &name).map(|()| Some(node))
                    }
                    None => {
                        self.renaming = self.start_rename(node);
                        Ok(Some(node))
                    }
                }
            }
            Verb::NewPanel => self.draft.add_panel(node.tab()).map(Some),
            Verb::NewColumn(kind) => self.draft.add_column(node, kind).map(Some),
            Verb::NewRow => self.draft.add_row(node).map(Some),
            Verb::Separator => self.draft.add_separator(node).map(Some),
            Verb::RestoreTab => {
                if let Some(tab) = self.draft.tabs.get(node.tab()) {
                    let name = tab.name.clone();
                    self.draft.restore_tab(&name);
                }
                Ok(Some(node))
            }
        };
        match result {
            Ok(next) => self.selected = next,
            Err(why) => self.refused = Some(why),
        }
    }

    /// The text to start renaming `node` from, when it can be renamed.
    fn start_rename(&self, node: Node) -> Renaming {
        let name = match node {
            Node::Tab(t) => self.draft.tabs.get(t).map(|t| t.name.clone()),
            Node::Panel(t, p) => self.draft.tabs.get(t)?.panel.get(p).map(|p| p.name.clone()),
            _ => None,
        }?;
        Some((node, name, false))
    }
}

pub(super) fn refusal(why: Refused) -> String {
    match why {
        Refused::Name => t!("A name is 1 to 24 characters."),
        Refused::Taken => t!("Another tab has that name."),
        Refused::TabLimit => t!("The ribbon has the most tabs it can."),
        Refused::PanelLimit => t!("A tab has the most panels it can."),
        Refused::RowLimit => t!("A column holds at most three rows."),
        Refused::CellLimit => t!("A row holds at most five cells."),
        Refused::StackLimit => t!("A stack holds at most three buttons."),
        Refused::BuiltIn => t!("The ribbon's own tabs keep their names and places."),
        Refused::Control => t!("The ribbon's own controls cannot be copied."),
        Refused::NoRoom => t!("That does not go there."),
    }
    .into()
}
