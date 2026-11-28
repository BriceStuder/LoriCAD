//! The Blocks palette in its dock tab, and carrying out what it asks.

use std::sync::Arc;

use eframe::egui;

use super::panels::PanelViewer;
use crate::blocks_palette::{place, InsertOptions, Request};
use crate::content_manager::Env;
use crate::state::AppState;

impl PanelViewer<'_> {
    pub(super) fn blocks(&mut self, ui: &mut egui::Ui) {
        let defaults = Arc::clone(self.state.defaults());
        let doc = &self.state.docs[self.state.active];
        let env = Env {
            library: &defaults.library,
            document: doc.session.document(),
            revision: doc.session.revision(),
        };
        let dialogs = &mut self.state.command_dialogs;
        let thumbs = dialogs.content.thumbnails();
        let kept = &mut self.state.settings.blocks_palette;
        let requests = dialogs.blocks.show(ui, self.theme, &env, thumbs, kept);
        for request in requests {
            self.state.palette_request(request);
        }
    }
}

impl AppState {
    /// Carries out what the Blocks palette asked for.
    pub(crate) fn palette_request(&mut self, request: Request) {
        match request {
            Request::Insert(name) => {
                let options = self.settings.blocks_palette.insert;
                self.insert_from_palette(name, options);
            }
            Request::Rename(id, name) => {
                let before = self.session().revision();
                let result = self.rename_block(id, &name);
                let after = self.session().revision();
                if let Ok(Some(old)) = &result {
                    let thumbs = self.command_dialogs.content.thumbnails();
                    thumbs.drawing_block_renamed(old, name.trim(), (before, after));
                }
                self.command_dialogs.blocks.renamed(result);
            }
            Request::SetUnit(id, unit) => {
                let before = self.session().revision();
                let result = self.set_block_unit(id, unit);
                let after = self.session().revision();
                let thumbs = self.command_dialogs.content.thumbnails();
                match result {
                    Ok(Some(said)) => {
                        thumbs.drawing_unchanged((before, after));
                        self.command_dialogs.blocks.say(said);
                    }
                    Ok(None) => {}
                    Err(why) => self.command_dialogs.blocks.say(why),
                }
            }
            Request::Edit(id) => self.open_block_editor(id),
            Request::AddToLibrary(name) => {
                let defaults = Arc::clone(self.defaults());
                let doc = &self.docs[self.active];
                let env = Env {
                    library: &defaults.library,
                    document: doc.session.document(),
                    revision: doc.session.revision(),
                };
                self.command_dialogs.content.add_drawing_block(&name, &env);
            }
        }
    }

    /// Places the drawing's block `name` with the palette's options. Any
    /// command running is ended first, as a ribbon button does.
    pub(crate) fn insert_from_palette(&mut self, name: String, options: InsertOptions) {
        self.start_command("INSERT", move |ed| {
            let lookup = name.clone();
            match ed.read(move |doc| doc.block_named(&lookup).cloned())? {
                Some(block) => place::place(ed, block, options),
                None => {
                    ed.say(opendraft_commands::Wording::new(
                        opendraft_ui::key!("Block \"%{name}\" not found."),
                        &[("name", &name)],
                    ));
                    Ok(())
                }
            }
        });
    }
}
