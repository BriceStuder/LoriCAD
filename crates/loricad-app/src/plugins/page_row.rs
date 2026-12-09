//! One plugin in the Plugins page's list: a line that opens to its details.

use eframe::egui;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use super::page::{Request, View};
use super::{Manifest, Permissions, Plugin, Source, Status};
use crate::settings::Settings;

/// A failed plugin's dot and message.
const FAILED: egui::Color32 = egui::Color32::from_rgb(224, 108, 108);

/// The side of a plugin's picture.
const ICON: f32 = 44.0;

/// The line for one plugin. The picture and the name lead; under the name its
/// first line of description, then the version and where it came from in small
/// type. At the right the switch, with how the plugin is running beside it. The
/// name, the description or Details opens the rest; a plugin that failed stays
/// open to show why.
pub fn row(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings, plugin: &Plugin, view: &View) {
    let id = ui.make_persistent_id(("plugin-row", &plugin.id));
    let problem = plugin.problem();
    let failed = matches!(view.runner.status(&plugin.id), Status::Failed(_));
    let mut asked = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let open = asked || failed || problem.is_some();
    let was_on = draft.plugins_enabled.contains(&plugin.id) && problem.is_none();
    let mut on = was_on;
    let mut clicked = false;
    ui.add_space(6.0);
    egui::Sides::new()
        .shrink_left()
        .truncate()
        .height(ICON)
        .show(
            ui,
            |ui| {
                icon(ui, theme, plugin, view, was_on);
                ui.vertical(|ui| clicked = title(ui, theme, plugin, open));
            },
            |ui| {
                widgets::switch(ui, theme, &mut on, problem.is_none());
                if problem.is_none() {
                    status(ui, theme, plugin, view);
                }
            },
        );
    if clicked {
        asked = !asked;
        ui.data_mut(|d| d.insert_temp(id, asked));
    }
    if open {
        // Level with the name, past the picture.
        let left = ICON + ui.spacing().item_spacing.x;
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: left as i8,
                ..Default::default()
            })
            .show(ui, |ui| match (&problem, &plugin.manifest) {
                (Some(problem), _) => {
                    ui.label(egui::RichText::new(problem).color(theme.colors.text));
                }
                (None, Ok(m)) => details(ui, theme, plugin, m, view),
                (None, Err(_)) => {}
            });
    }
    ui.add_space(6.0);
    if on != was_on {
        set_enabled(draft, &plugin.id, on);
    }
}

/// The name, its first line of description and a small line with the version,
/// where it came from and the Details link. True when one of them was clicked.
fn title(ui: &mut egui::Ui, theme: &Theme, plugin: &Plugin, open: bool) -> bool {
    let c = &theme.colors;
    let mut clicked = false;
    clicked |= link(
        ui,
        egui::RichText::new(plugin.title())
            .size(theme.font_size_body + 2.5)
            .strong()
            .color(c.text),
    );
    let Ok(m) = &plugin.manifest else {
        return clicked;
    };
    // Open, the whole description is below, so the line would only repeat it.
    if !open {
        let line = m.description.lines().next().unwrap_or_default();
        let label = egui::Label::new(egui::RichText::new(line).color(c.text_weak)).truncate();
        clicked |= ui
            .add(label.sense(egui::Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
    }
    ui.horizontal(|ui| {
        let source = match plugin.source {
            Source::Bundled => t!("Bundled"),
            Source::User => t!("Installed by you"),
        };
        weak(ui, theme, &format!("{} · {source}", m.version));
        let word = if open {
            t!("Hide details")
        } else {
            t!("Details")
        };
        clicked |= link(
            ui,
            egui::RichText::new(word)
                .size(theme.font_size_small)
                .color(c.accent_text),
        );
    });
    clicked
}

/// A piece of text that can be clicked; true when it was.
fn link(ui: &mut egui::Ui, text: egui::RichText) -> bool {
    ui.add(egui::Label::new(text).sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// How the plugin is running; the button that goes with it (Restart, or Try again after a failure). Added right to
/// left: the button first, then the words beside it.
fn status(ui: &mut egui::Ui, theme: &Theme, plugin: &Plugin, view: &View) {
    let again = |ui: &mut egui::Ui, label: &str| {
        if widgets::secondary_button(ui, theme, label).clicked() {
            *view.request.borrow_mut() = Some(Request::Restart(plugin.id.clone()));
        }
    };
    match view.runner.status(&plugin.id) {
        Status::Running => {
            again(ui, &t!("Restart"));
            dot_label(ui, theme, &t!("Running"), Some(theme.colors.accent));
        }
        Status::Failed(_) => {
            again(ui, &t!("Try again"));
            dot_label(ui, theme, &t!("Failed"), Some(FAILED));
        }
        Status::Preparing => dot_label(ui, theme, &t!("Installing packages…"), None),
        Status::Finished => dot_label(ui, theme, &t!("Finished"), None),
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

/// The plugin's picture, or its first letter in a tile when it has none; dimmed
/// while the plugin is off, so what is switched on stands out in the list.
fn icon(ui: &mut egui::Ui, theme: &Theme, plugin: &Plugin, view: &View, on: bool) {
    let side = egui::vec2(ICON, ICON);
    if let Some(texture) = view.icons.borrow_mut().get(ui.ctx(), plugin) {
        let tint = if on {
            egui::Color32::WHITE
        } else {
            egui::Color32::from_white_alpha(110)
        };
        ui.add(egui::Image::new(texture).fit_to_exact_size(side).tint(tint));
        return;
    }
    let (rect, _) = ui.allocate_exact_size(side, egui::Sense::hover());
    ui.painter().rect_filled(rect, 6.0, theme.colors.surface);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        plugin.title().chars().next().unwrap_or('?').to_uppercase(),
        egui::FontId::proportional(theme.font_size_heading + 6.0),
        if on {
            theme.colors.text
        } else {
            theme.colors.text_weak
        },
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
