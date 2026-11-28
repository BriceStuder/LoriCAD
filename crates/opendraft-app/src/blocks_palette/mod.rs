//! The Blocks palette: the blocks the user can insert, as thumbnails, with
//! the insertion options under them. One click on a block starts placing
//! it (see [`place`]). The palette docks and floats like Layers; what it
//! remembers between sessions is [`Remembered`], kept with the settings.
//!
//! Each frame the palette draws from the drawing and collects [`Request`]s,
//! which the app carries out after drawing (it owns the commands).

use eframe::egui;
use opendraft_content::library::fold;
use opendraft_core::{BlockId, Document};
use opendraft_ui::{icons, Theme};
use rust_i18n::t;
use serde::{Deserialize, Serialize};

use crate::content_manager::chrome::{choice, icon_button};
use crate::content_manager::thumbnails::Thumbnails;
use crate::content_manager::Env as LibraryEnv;

mod grid;
mod options_ui;
pub mod place;

pub use place::{InsertOptions, LiveOptions};

/// The palette's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tab {
    /// The named blocks of the open drawing.
    #[default]
    Drawing,
}

/// What the palette keeps from one session to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Remembered {
    pub tab: Tab,
    /// Large thumbnails instead of small ones.
    pub large: bool,
    pub insert: InsertOptions,
}

/// What the palette asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Place this block of the drawing, by name, with the palette's options.
    Insert(String),
    /// Rename a block of the drawing; the answer comes back through
    /// [`Palette::renamed`].
    Rename(BlockId, String),
    /// Open the Block Editor on it.
    Edit(BlockId),
    /// Add it to the library (the Content Manager takes it from there).
    AddToLibrary(String),
    /// Open the Content Manager.
    ContentManager,
}

/// A block's name being typed in place of its label.
#[derive(Clone, Debug)]
struct Renaming {
    id: BlockId,
    text: String,
    /// The field has been given the keys once; it is not given them again.
    focused: bool,
}

/// What the palette holds while the program runs.
#[derive(Default)]
pub struct Palette {
    filter: String,
    renaming: Option<Renaming>,
    /// A line under the thumbnails: why a rename was refused, say.
    status: String,
    /// The insertion options as shown, which a placement under way reads.
    live: LiveOptions,
}

/// A block the Drawing tab lists.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub id: BlockId,
    pub name: String,
}

/// The named blocks of `doc` whose name has every word of `filter`
/// (accents and case aside), by name (accents and case aside too). Anonymous blocks (`*`) are left out.
pub fn drawing_blocks(doc: &Document, filter: &str) -> Vec<Listed> {
    let words: Vec<String> = fold(filter).split_whitespace().map(str::to_owned).collect();
    let mut found: Vec<Listed> = doc
        .blocks()
        .iter()
        .filter(|b| !b.name.starts_with('*'))
        .filter(|b| {
            let name = fold(&b.name);
            words.iter().all(|w| name.contains(w.as_str()))
        })
        .map(|b| Listed {
            id: b.id,
            name: b.name.clone(),
        })
        .collect();
    found.sort_by_key(|b| fold(&b.name));
    found
}

impl Palette {
    /// The insertion options as they are now, set to `options`, for a
    /// placement to follow.
    pub fn live(&self, options: InsertOptions) -> LiveOptions {
        if let Ok(mut live) = self.live.lock() {
            *live = options;
        }
        std::sync::Arc::clone(&self.live)
    }

    /// A block's name is being typed: the keys are the palette's.
    pub fn renaming(&self) -> bool {
        self.renaming.is_some()
    }

    /// Takes the app's answer to [`Request::Rename`]: the field closes, or
    /// stays open with the reason under the thumbnails.
    pub fn renamed(&mut self, result: Result<Option<String>, String>) {
        match result {
            Ok(_) => {
                self.renaming = None;
                self.status.clear();
            }
            Err(why) => self.status = why,
        }
    }

    /// Draws the palette into a dock tab.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        env: &LibraryEnv,
        thumbs: &mut Thumbnails,
        kept: &mut Remembered,
    ) -> Vec<Request> {
        thumbs.keep_current(env.library.stamp(), env.document, env.revision);
        let mut requests = Vec::new();
        let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(6, 4));
        egui::TopBottomPanel::top("blocks_palette_top")
            .frame(frame)
            .show_inside(ui, |ui| self.top(ui, theme, kept, &mut requests));
        egui::TopBottomPanel::bottom("blocks_palette_options")
            .frame(frame)
            .show_inside(ui, |ui| {
                if !self.status.is_empty() {
                    ui.label(&self.status);
                }
                options_ui::show(ui, &mut kept.insert);
                self.live(kept.insert);
            });
        egui::CentralPanel::default()
            .frame(frame)
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let blocks = drawing_blocks(env.document, &self.filter);
                        if blocks.is_empty() {
                            ui.weak(if self.filter.trim().is_empty() {
                                t!("This drawing has no blocks. Make one with BLOCK.")
                            } else {
                                t!("No block matches the filter.")
                            });
                        }
                        let size = grid::Size::of(kept.large);
                        grid::drawing(ui, theme, env, thumbs, &blocks, size, self, &mut requests);
                    });
            });
        requests
    }

    fn top(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        kept: &mut Remembered,
        requests: &mut Vec<Request>,
    ) {
        let drawing = t!("Drawing");
        choice(
            ui,
            theme,
            &mut kept.tab,
            &[(Tab::Drawing, drawing.as_ref())],
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let buttons = 3.0 * (24.0 + ui.spacing().item_spacing.x);
            ui.allocate_ui(
                egui::vec2((ui.available_width() - buttons).max(60.0), 24.0),
                |ui| {
                    opendraft_ui::widgets::text_field(ui, theme, &mut self.filter, &t!("Filter"));
                },
            );
            let soon = t!("Insert a block from a file… (coming soon)");
            icon_button(ui, theme, icons::INSERT_IMPORT, false, false, &soon);
            let manager = t!("Content Manager");
            if icon_button(ui, theme, icons::BLOCK_LIBRARY, false, true, &manager).clicked() {
                requests.push(Request::ContentManager);
            }
            let tip = t!("Large thumbnails");
            if icon_button(ui, theme, icons::HOME_VIEW_GRID, kept.large, true, &tip).clicked() {
                kept.large = !kept.large;
            }
        });
    }
}

#[cfg(test)]
mod tests;
