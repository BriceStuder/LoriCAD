//! One plugin in the Plugins page's list: a line that opens to its details.

use eframe::egui::{self, collapsing_header::CollapsingState};
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use super::page::{Request, View};
use super::{Manifest, Permissions, Plugin, Source, Status};
use crate::settings::Settings;

/// A failed plugin's dot and message.
const FAILED: egui::Color32 = egui::Color32::from_rgb(224, 108, 108);

/// The line for one plugin: an arrow that opens its details, the switch, the
/// picture, the name with its first line of description, and at the right how
/// it is running. A plugin that failed stays open to show why.
pub fn row(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings, plugin: &Plugin, view: &View) {
    let id = ui.make_persistent_id(("plugin-row", &plugin.id));
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, false);
    if matches!(view.runner.status(&plugin.id), Status::Failed(_)) {
        state.set_open(true);
    }
    let open = state.is_open();
    let problem = plugin.problem();
    let was_on = draft.plugins_enabled.contains(&plugin.id) && problem.is_none();
    let mut on = was_on;
    state
        .show_header(ui, |ui| {
            egui::Sides::new().shrink_left().truncate().show(
                ui,
                |ui| {
                    let usable = problem.is_none();
                    ui.add_enabled(usable, egui::Checkbox::without_text(&mut on));
                    icon(ui, theme, plugin, view);
                    ui.vertical(|ui| title(ui, theme, plugin, was_on, open));
                },
                |ui| {
                    if problem.is_none() {
                        status(ui, theme, plugin, view, was_on);
                    }
                },
            );
        })
        .body(|ui| {
            // Level with the name, past the switch and the picture.
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 74,
                    ..Default::default()
                })
                .show(ui, |ui| match (&problem, &plugin.manifest) {
                    (Some(problem), _) => {
                        ui.label(egui::RichText::new(problem).color(theme.colors.text));
                    }
                    (None, Ok(m)) => details(ui, theme, plugin, m, view),
                    (None, Err(_)) => {}
                });
        });
    if on != was_on {
        set_enabled(draft, &plugin.id, on);
    }
}

/// The name and where it came from, and the first line of what it does.
fn title(ui: &mut egui::Ui, theme: &Theme, plugin: &Plugin, on: bool, open: bool) {
    let colour = if on {
        theme.colors.text
    } else {
        theme.colors.text_weak
    };
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(plugin.title()).strong().color(colour));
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
    });
    // Open, the whole description is below, so the line would only repeat it.
    if let (Ok(m), false) = (&plugin.manifest, open) {
        let line = m.description.lines().next().unwrap_or_default();
        ui.add(
            egui::Label::new(
                egui::RichText::new(line)
                    .size(theme.font_size_small)
                    .color(theme.colors.text_weak),
            )
            .truncate(),
        );
    }
}

/// How the plugin is running, and what pressing OK will change; the button
/// that goes with it (Restart, or Try again after a failure). Added right to
/// left: the button first, then the words beside it.
fn status(ui: &mut egui::Ui, theme: &Theme, plugin: &Plugin, view: &View, on: bool) {
    let again = |ui: &mut egui::Ui, label: &str| {
        if widgets::secondary_button(ui, theme, label).clicked() {
            *view.request.borrow_mut() = Some(Request::Restart(plugin.id.clone()));
        }
    };
    match view.runner.status(&plugin.id) {
        Status::Running => {
            again(ui, &t!("Restart"));
            dot_label(ui, theme, &t!("Running"), Some(theme.colors.accent));
            if !on {
                weak(ui, theme, &t!("Stops when you press OK"));
            }
        }
        Status::Failed(_) => {
            again(ui, &t!("Try again"));
            dot_label(ui, theme, &t!("Failed"), Some(FAILED));
        }
        Status::Preparing => dot_label(ui, theme, &t!("Installing packages…"), None),
        Status::Finished => dot_label(ui, theme, &t!("Finished"), None),
        Status::Stopped if on => weak(ui, theme, &t!("Starts when you press OK")),
        Status::Stopped => {}
    }
}

/// A short state word with a small coloured dot before it.
fn dot_label(ui: &mut egui::Ui, theme: &Theme, text: &str, dot: Option<egui::Color32>) {
    ui.label(
        egui::RichText::new(text)
            .size(theme.font_size_small)
            .color(theme.colors.text),
    );
    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
    let colour = dot.unwrap_or(theme.colors.text_disabled);
    ui.painter().circle_filled(rect.center(), 3.5, colour);
}

/// What opens under the line: the whole description, who made it, what it
/// may do, why it failed, and Remove for one the user installed.
fn details(ui: &mut egui::Ui, theme: &Theme, plugin: &Plugin, m: &Manifest, view: &View) {
    if !m.description.is_empty() {
        ui.label(egui::RichText::new(&m.description).color(theme.colors.text));
    }
    if let Some(line) = credits(m) {
        weak(ui, theme, &line);
    }
    ui.horizontal_wrapped(|ui| {
        weak(ui, theme, &t!("Asks for"));
        for word in asks(&m.permissions) {
            chip(ui, theme, &word);
        }
    });
    match view.runner.status(&plugin.id) {
        Status::Failed(why) => {
            ui.label(
                egui::RichText::new(why)
                    .size(theme.font_size_small)
                    .color(FAILED),
            );
        }
        Status::Preparing => weak(
            ui,
            theme,
            &t!("Installing its Python packages. This needs the internet the first time."),
        ),
        _ => {}
    }
    if plugin.source == Source::User {
        ui.add_space(2.0);
        remove_button(ui, theme, plugin, view);
    }
    ui.add_space(4.0);
}

/// A small rounded tag.
fn chip(ui: &mut egui::Ui, theme: &Theme, text: &str) {
    egui::Frame::new()
        .fill(theme.colors.surface)
        .corner_radius(egui::CornerRadius::same(theme.pill_radius))
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| weak(ui, theme, text));
}

/// The plugin's picture, or its first letter in a tile when it has none.
fn icon(ui: &mut egui::Ui, theme: &Theme, plugin: &Plugin, view: &View) {
    let side = egui::vec2(32.0, 32.0);
    if let Some(texture) = view.icons.borrow_mut().get(ui.ctx(), plugin) {
        ui.add(egui::Image::new(texture).fit_to_exact_size(side));
        return;
    }
    let (rect, _) = ui.allocate_exact_size(side, egui::Sense::hover());
    ui.painter().rect_filled(rect, 4.0, theme.colors.surface);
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
fn credits(m: &Manifest) -> Option<String> {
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

/// The permissions a plugin asks for, one short phrase each.
fn asks(p: &Permissions) -> Vec<String> {
    let mut items = Vec::new();
    if p.read {
        items.push(t!("Read drawings").to_string());
    }
    if p.write {
        items.push(t!("Change drawings").to_string());
    }
    if p.commands {
        items.push(t!("Run commands").to_string());
    }
    if p.files {
        items.push(t!("Open and save files").to_string());
    }
    if items.is_empty() {
        items.push(t!("Nothing").to_string());
    }
    items
}

pub fn weak(ui: &mut egui::Ui, theme: &Theme, text: &str) {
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
        assert_eq!(asks(&p), ["Read drawings", "Open and save files"]);
        assert_eq!(asks(&Permissions::default()), ["Nothing"]);
    }
}
