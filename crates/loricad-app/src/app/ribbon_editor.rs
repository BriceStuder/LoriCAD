//! The Customize Ribbon dialog: a tree of the ribbon's tabs, panels, columns,
//! rows and buttons, with a right-click menu, edited as a draft of the
//! user's ribbon file (`ribbon.toml`, see `ribbon_overlay.rs`) and written
//! when saved.

use eframe::egui;
use loricad_commands::Command;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use super::LoriCADApp;
use crate::ribbon_def::{catalogue, declared_normal};
use crate::ribbon_overlay::{Clip, Draft, Node, Overlay, Refused};
use crate::state::AppState;
use palette::{Ask, Palette};
use tree::{Renaming, Request, Verb};

mod palette;
mod tree;

/// The command, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![Command::new(
        "manage.ribbon_edit",
        "Customize Ribbon",
        AppState::open_ribbon_editor,
    )
    .global()
    .when(|s| !s.modal_open())]
}

pub(crate) struct Editor {
    draft: Draft,
    selected: Option<Node>,
    clip: Option<Clip>,
    renaming: Renaming,
    palette: Palette,
    refused: Option<Refused>,
    problems: Vec<String>,
    confirm_reset: bool,
    confirm_discard: bool,
}

#[derive(Default, PartialEq)]
enum Action {
    #[default]
    KeepOpen,
    Save,
    Close,
    AskToDiscard,
}

impl LoriCADApp {
    pub(super) fn ribbon_editor_window(&mut self, ctx: &egui::Context) {
        let dialogs = &mut self.state.command_dialogs;
        if std::mem::take(&mut dialogs.ribbon_editor_wanted) && dialogs.ribbon_editor.is_none() {
            dialogs.ribbon_editor = Some(Editor::new(self.ribbon_overlay.overlay()));
        }
        let Some(mut editor) = dialogs.ribbon_editor.take() else {
            return;
        };
        let dirty = editor.draft.is_changed();
        let room = ctx.content_rect().size();
        let width = (room.x - 60.0).clamp(420.0, 860.0);
        let height = (room.y - 330.0).clamp(140.0, 460.0);
        let mut open = true;
        let action = widgets::dialog(
            ctx,
            &self.theme,
            &t!("Customize Ribbon"),
            &mut open,
            width,
            |ui| editor.show(ui, &self.theme, height, dirty),
        )
        .unwrap_or_default();
        let action = if !open && action == Action::KeepOpen {
            Action::AskToDiscard
        } else {
            action
        };
        let keep_open = match action {
            Action::Save | Action::Close => false,
            Action::KeepOpen => true,
            Action::AskToDiscard if editor.confirm_discard => {
                editor.confirm_discard = false;
                true
            }
            Action::AskToDiscard if dirty => {
                editor.confirm_discard = true;
                true
            }
            Action::AskToDiscard => false,
        };
        if keep_open {
            self.state.command_dialogs.ribbon_editor = Some(editor);
            return;
        }
        self.state.cmdline.focus = true;
        if action == Action::Save {
            self.save_ribbon(&editor.draft);
        }
    }

    /// Write the draft as the user's ribbon file and use it from now on.
    fn save_ribbon(&mut self, draft: &Draft) {
        let (text, _) = draft.text(&catalogue());
        let Some(dir) = crate::profile::app_data() else {
            return;
        };
        let path = dir.join(crate::ribbon_overlay::FILE);
        let written = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &text));
        if let Err(e) = written {
            let line = format!("{}: {e}", crate::ribbon_overlay::FILE);
            self.state.cmdline.say(line);
            return;
        }
        let (overlay, _) = Overlay::parse(&text, &catalogue());
        self.ribbon_overlay.set(overlay);
    }
}

impl Editor {
    pub(crate) fn new(current: &Overlay) -> Self {
        Self {
            draft: Draft::new(current, &declared_normal()),
            selected: None,
            clip: None,
            renaming: None,
            palette: Palette::default(),
            refused: None,
            problems: Vec::new(),
            confirm_reset: false,
            confirm_discard: false,
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, theme: &Theme, height: f32, dirty: bool) -> Action {
        if self.confirm_discard {
            ui.label(t!("Discard unsaved ribbon changes?"));
            return ui
                .horizontal(|ui| {
                    if widgets::primary_button(ui, theme, &t!("Discard")).clicked() {
                        return Action::Close;
                    }
                    if widgets::secondary_button(ui, theme, &t!("Keep editing")).clicked() {
                        self.confirm_discard = false;
                    }
                    Action::KeepOpen
                })
                .inner;
        }
        if self.confirm_reset {
            ui.label(t!(
                "Restore the built-in ribbon? Your changes are removed when you save."
            ));
            ui.horizontal(|ui| {
                if widgets::primary_button(ui, theme, &t!("Reset All")).clicked() {
                    self.draft.reset();
                    self.selected = None;
                    self.confirm_reset = false;
                }
                if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                    self.confirm_reset = false;
                }
            });
            return Action::KeepOpen;
        }
        self.toolbar(ui, theme);
        ui.add_space(4.0);
        let can_paste = self.clip.is_some();
        let can_add = self.selected.is_some();
        let pane = egui::Layout::top_down(egui::Align::Min);
        let half = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).floor() - 1.0;
        let (requests, ask) = ui
            .horizontal_top(|ui| {
                let requests = ui
                    .allocate_ui_with_layout(egui::vec2(half, height), pane, |ui| {
                        egui::ScrollArea::both()
                            .id_salt("ribbon-editor-tree")
                            .max_height(height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let sel = self.selected;
                                tree::show(ui, &self.draft, sel, &mut self.renaming, can_paste)
                            })
                            .inner
                    })
                    .inner;
                let ask = ui
                    .allocate_ui_with_layout(egui::vec2(half, height), pane, |ui| {
                        self.palette.show(ui, &self.draft, height - 70.0, can_add)
                    })
                    .inner;
                (requests, ask)
            })
            .inner;
        if let (Ask::Add(id), Some(at)) = (ask, self.selected) {
            self.refused = None;
            match self.draft.add_command(at, &id) {
                Ok(node) => self.selected = Some(node),
                Err(why) => self.refused = Some(why),
            }
        }
        for request in requests {
            self.apply(request);
        }
        self.keys(ui);
        self.status(ui);
        ui.separator();
        ui.horizontal(|ui| {
            let save = ui
                .add_enabled_ui(dirty, |ui| widgets::primary_button(ui, theme, &t!("Save")))
                .inner;
            if save.clicked() {
                let (_, problems) = self.draft.text(&catalogue());
                if problems.is_empty() {
                    return Action::Save;
                }
                self.problems = problems;
            }
            if widgets::secondary_button(ui, theme, &t!("Cancel")).clicked() {
                return Action::AskToDiscard;
            }
            if !self.draft.is_default()
                && widgets::secondary_button(ui, theme, &t!("Reset All")).clicked()
            {
                self.confirm_reset = true;
            }
            Action::KeepOpen
        })
        .inner
    }

    /// The buttons that do what the menu does to the node picked.
    fn toolbar(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let at = self.selected;
        ui.horizontal_wrapped(|ui| {
            if widgets::secondary_button(ui, theme, &t!("New Tab")).clicked() {
                self.refused = None;
                match self.draft.add_tab() {
                    Ok(node) => self.selected = Some(node),
                    Err(why) => self.refused = Some(why),
                }
            }
            let missing = self.draft.missing();
            if !missing.is_empty() {
                ui.menu_button(t!("Restore Tab"), |ui| {
                    for name in missing {
                        if ui.button(loricad_ui::i18n::tr_in(&name)).clicked() {
                            self.draft.restore_tab(&name);
                            ui.close();
                        }
                    }
                });
            }
            let Some(node) = at else {
                return;
            };
            for (text, verb) in [
                (t!("Move Up"), Verb::Up),
                (t!("Move Down"), Verb::Down),
                (t!("Duplicate"), Verb::Duplicate),
                (t!("Delete"), Verb::Delete),
            ] {
                if widgets::secondary_button(ui, theme, &text).clicked() {
                    self.apply(Request::Do(node, verb));
                }
            }
        });
    }

    fn keys(&mut self, ui: &egui::Ui) {
        let Some(node) = self.selected else {
            return;
        };
        if self.renaming.is_some() || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let (delete, f2) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::F2),
            )
        });
        if delete {
            self.apply(Request::Do(node, Verb::Delete));
        } else if f2 {
            self.apply(Request::Do(node, Verb::Rename));
        }
    }

    fn status(&self, ui: &mut egui::Ui) {
        let error = ui.visuals().error_fg_color;
        if let Some(why) = self.refused {
            ui.colored_label(error, refusal(why));
        }
        for problem in &self.problems {
            ui.colored_label(error, problem);
        }
        if self.refused.is_none() && self.problems.is_empty() {
            ui.weak(t!("Right-click an entry for its menu."));
        }
    }

    fn apply(&mut self, request: Request) {
        self.refused = None;
        self.problems.clear();
        let (node, verb) = match request {
            Request::Select(node) => {
                self.selected = Some(node);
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

fn refusal(why: Refused) -> String {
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
