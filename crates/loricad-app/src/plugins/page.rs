//! The Plugins page of the Settings dialog.

use eframe::egui;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use std::cell::RefCell;

use super::icons::Icons;
use super::{Permissions, Plugin, Runner, Source, Status};
use crate::settings::Settings;

/// What the user asked for on the page; the dialog does it once the page has
/// been drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    InstallFile,
    InstallFolder,
    Remove(String),
    Restart(String),
}

/// What the page shows beside the settings: the plugins found and how each
/// one is running, and where its requests go.
pub struct View<'a> {
    pub found: &'a [Plugin],
    pub runner: &'a Runner,
    pub icons: &'a RefCell<Icons>,
    pub request: &'a RefCell<Option<Request>>,
}

pub fn page(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings, view: &View) {
    widgets::group_box(ui, theme, &t!("Plugins"), |ui| {
        weak(
            ui,
            theme,
            &t!("Plugins add commands to LoriCAD. They are programs that run as you, with no sandbox, so switch on only the ones you trust. A plugin starts when you press OK or Apply, and stops when you switch it off."),
        );
        if view.found.is_empty() {
            ui.add_space(4.0);
            weak(ui, theme, &t!("No plugins found."));
        }
        for plugin in view.found {
            ui.add_space(6.0);
            row(ui, theme, draft, plugin, view);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if widgets::secondary_button(ui, theme, &t!("Install from file…")).clicked() {
                *view.request.borrow_mut() = Some(Request::InstallFile);
            }
            if widgets::secondary_button(ui, theme, &t!("Install from folder…")).clicked() {
                *view.request.borrow_mut() = Some(Request::InstallFolder);
            }
        });
        ui.add_space(8.0);
        folders(ui, theme);
    });
}

fn row(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings, plugin: &Plugin, view: &View) {
    let runner = view.runner;
    let problem = plugin.problem();
    let mut on = draft.plugins_enabled.contains(&plugin.id) && problem.is_none();
    ui.horizontal(|ui| {
        icon(ui, theme, plugin, view);
        let changed = ui
            .add_enabled(
                problem.is_none(),
                egui::Checkbox::new(&mut on, plugin.title()),
            )
            .changed();
        if changed {
            set_enabled(draft, &plugin.id, on);
        }
        let source = match plugin.source {
            Source::Bundled => t!("Bundled"),
            Source::User => t!("Installed by you"),
        };
        let version = plugin
            .manifest
            .as_ref()
            .map(|m| format!("{} · ", m.version))
            .unwrap_or_default();
        weak(ui, theme, &format!("{version}{source}"));
        if plugin.source == Source::User {
            remove_button(ui, theme, plugin, view);
        }
    });
    ui.indent(plugin.id.as_str(), |ui| {
        if let Some(problem) = problem {
            ui.label(egui::RichText::new(problem).color(theme.colors.text));
        } else if let Ok(m) = &plugin.manifest {
            if !m.description.is_empty() {
                weak(ui, theme, &m.description);
            }
            if let Some(line) = credits(m) {
                weak(ui, theme, &line);
            }
            weak(ui, theme, &asks(&m.permissions));
            match runner.status(&plugin.id) {
                Status::Running => {
                    ui.horizontal(|ui| {
                        weak(ui, theme, &t!("Running"));
                        if widgets::secondary_button(ui, theme, &t!("Restart")).clicked() {
                            *view.request.borrow_mut() = Some(Request::Restart(plugin.id.clone()));
                        }
                    });
                }
                Status::Finished => weak(ui, theme, &t!("Finished")),
                Status::Failed(why) => {
                    ui.label(
                        egui::RichText::new(format!("{} {why}", t!("Failed:")))
                            .size(theme.font_size_small)
                            .color(theme.colors.text),
                    );
                }
                Status::Preparing => weak(
                    ui,
                    theme,
                    &t!("Installing its Python packages. This needs the internet the first time."),
                ),
                Status::Stopped => {}
            }
        }
    });
}

/// The plugin's picture, or its first letter in a tile when it has none.
fn icon(ui: &mut egui::Ui, theme: &Theme, plugin: &Plugin, view: &View) {
    let side = egui::vec2(28.0, 28.0);
    if let Some(texture) = view.icons.borrow_mut().get(ui.ctx(), plugin) {
        ui.add(egui::Image::new(texture).fit_to_exact_size(side));
        return;
    }
    let (rect, _) = ui.allocate_exact_size(side, egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 4.0, theme.colors.panel_raised);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        plugin.title().chars().next().unwrap_or('?').to_uppercase(),
        egui::FontId::proportional(theme.font_size_small + 3.0),
        theme.colors.text_weak,
    );
}

/// Remove, asked for twice so one stray click does nothing.
fn remove_button(ui: &mut egui::Ui, theme: &Theme, plugin: &Plugin, view: &View) {
    let id = ui.scope_id().with(("plugin-remove", &plugin.id));
    let sure = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let label = if sure {
        t!("Click again to remove")
    } else {
        t!("Remove")
    };
    if widgets::secondary_button(ui, theme, &label).clicked() {
        if sure {
            *view.request.borrow_mut() = Some(Request::Remove(plugin.id.clone()));
        }
        ui.data_mut(|d| d.insert_temp(id, !sure));
    }
}

/// "by Author · Licence", whichever of the two are known.
fn credits(m: &super::Manifest) -> Option<String> {
    let mut parts = Vec::new();
    if !m.author.is_empty() {
        parts.push(format!("{} {}", t!("by"), m.author));
    }
    if !m.licence.is_empty() {
        parts.push(m.licence.clone());
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Turn a plugin on or off in the saved list, keeping it free of repeats.
pub fn set_enabled(draft: &mut Settings, id: &str, on: bool) {
    draft.plugins_enabled.retain(|i| i != id);
    if on {
        draft.plugins_enabled.push(id.to_string());
    }
}

/// The permissions a plugin asks for, in words.
fn asks(p: &Permissions) -> String {
    let mut items = Vec::new();
    if p.read {
        items.push(t!("read the drawings"));
    }
    if p.write {
        items.push(t!("change the drawings"));
    }
    if p.commands {
        items.push(t!("run commands"));
    }
    if p.files {
        items.push(t!("open and save files"));
    }
    if items.is_empty() {
        return t!("Asks for no permissions").to_string();
    }
    format!("{} {}", t!("Asks to:"), items.join(", "))
}

fn folders(ui: &mut egui::Ui, theme: &Theme) {
    for (label, dir) in [
        (t!("Bundled plugins"), super::bundled_dir()),
        (t!("Your plugins"), super::user_dir()),
    ] {
        let Some(dir) = dir else { continue };
        ui.horizontal(|ui| {
            ui.label(label);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(dir.display().to_string())
                        .size(theme.font_size_small)
                        .color(theme.colors.text_weak),
                )
                .truncate(),
            )
            .on_hover_text(dir.display().to_string());
            if dir.is_dir() && widgets::secondary_button(ui, theme, &t!("Open folder")).clicked() {
                let _ = crate::reveal::open_folder(&dir);
            }
        });
    }
}

fn weak(ui: &mut egui::Ui, theme: &Theme, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_on_and_off_keeps_the_list_clean() {
        let mut s = Settings::default();
        set_enabled(&mut s, "a", true);
        set_enabled(&mut s, "a", true);
        set_enabled(&mut s, "b", true);
        assert_eq!(s.plugins_enabled, ["a", "b"]);
        set_enabled(&mut s, "a", false);
        assert_eq!(s.plugins_enabled, ["b"]);
    }

    #[test]
    fn permissions_are_listed_in_words() {
        let p = Permissions {
            read: true,
            files: true,
            ..Default::default()
        };
        assert_eq!(asks(&p), "Asks to: read the drawings, open and save files");
        assert_eq!(asks(&Permissions::default()), "Asks for no permissions");
    }
}
