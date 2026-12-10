//! The Plugins page of the Settings dialog.

use eframe::egui;
use loricad_ui::{widgets, Theme};
use rust_i18n::t;

use std::cell::RefCell;

use super::icons::Icons;
use super::page_row::{row, weak};
use super::{Plugin, Runner, Status};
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
            &t!("Plugins add commands to LoriCAD. They run as you, with no sandbox, so switch on only the ones you trust. A plugin starts when you press OK or Apply."),
        );
        ui.add_space(6.0);
        let (query, enabled_only) = toolbar(ui, theme, view);
        ui.add_space(6.0);
        let shown: Vec<&Plugin> = view
            .found
            .iter()
            .filter(|p| matches(p, &query, enabled_only, draft))
            .collect();
        if shown.is_empty() {
            let none = if view.found.is_empty() {
                t!("No plugins found. Install one, or put its folder in Your plugins.")
            } else {
                t!("No plugins match.")
            };
            weak(ui, theme, &none);
        } else {
            list(ui, theme, draft, &shown, view);
        }
    });
}

/// What pressing OK or Apply will do to the plugins, in a sentence for the foot
/// of the Settings dialog: which will start and which will stop. `None` when
/// what is switched on already matches what is running.
pub fn pending(found: &[Plugin], runner: &Runner, draft: &Settings) -> Option<String> {
    let (mut start, mut stop) = (Vec::new(), Vec::new());
    for plugin in found.iter().filter(|p| p.problem().is_none()) {
        let wanted = draft.plugins_enabled.contains(&plugin.id);
        let going = !matches!(runner.status(&plugin.id), Status::Stopped);
        match (wanted, going) {
            (true, false) => start.push(plugin.title()),
            (false, true) => stop.push(plugin.title()),
            _ => {}
        }
    }
    let mut parts = Vec::new();
    if !start.is_empty() {
        parts.push(format!("start {}", names(&start)));
    }
    if !stop.is_empty() {
        parts.push(format!("stop {}", names(&stop)));
    }
    (!parts.is_empty()).then(|| {
        let what = parts.join(" and ");
        t!("Will %{what} when you press OK or Apply.", what = what).to_string()
    })
}

/// One or two names, or a count when there are more.
fn names(list: &[&str]) -> String {
    match list {
        [one] => (*one).to_string(),
        [a, b] => format!("{a} and {b}"),
        _ => crate::text::plural(list.len(), "plugin"),
    }
}

/// The search box, the Enabled only filter and the Install menu. Returns what
/// is being searched for and whether only switched-on plugins are wanted.
fn toolbar(ui: &mut egui::Ui, theme: &Theme, view: &View) -> (String, bool) {
    let id = ui.make_persistent_id("plugin-page-filter");
    let (mut query, mut enabled_only) = ui
        .data(|d| d.get_temp::<(String, bool)>(id))
        .unwrap_or_default();
    egui::Sides::new().shrink_left().show(
        ui,
        |ui| {
            widgets::text_field(ui, theme, &mut query, &t!("Search plugins"));
        },
        |ui| {
            ui.menu_button(t!("Install…"), |ui| {
                if ui.button(t!("From file…")).clicked() {
                    *view.request.borrow_mut() = Some(Request::InstallFile);
                    ui.close();
                }
                if ui.button(t!("From folder…")).clicked() {
                    *view.request.borrow_mut() = Some(Request::InstallFolder);
                    ui.close();
                }
            });
            ui.checkbox(&mut enabled_only, t!("Enabled only"));
        },
    );
    ui.data_mut(|d| d.insert_temp(id, (query.clone(), enabled_only)));
    (query, enabled_only)
}

/// Whether a plugin is wanted by the search words and the Enabled only box.
fn matches(plugin: &Plugin, query: &str, enabled_only: bool, draft: &Settings) -> bool {
    if enabled_only && !draft.plugins_enabled.contains(&plugin.id) {
        return false;
    }
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let description = plugin
        .manifest
        .as_ref()
        .map(|m| m.description.as_str())
        .unwrap_or_default();
    [plugin.title(), plugin.id.as_str(), description]
        .iter()
        .any(|text| text.to_lowercase().contains(&query))
}

/// The plugins in one bordered list, a thin line between rows.
fn list(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings, shown: &[&Plugin], view: &View) {
    egui::Frame::new()
        .fill(theme.colors.panel_raised)
        .stroke(egui::Stroke::new(1.0, theme.colors.divider))
        .corner_radius(egui::CornerRadius::same(theme.radius))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (n, plugin) in shown.iter().enumerate() {
                if n > 0 {
                    ui.separator();
                }
                row(ui, theme, draft, plugin, view);
            }
        });
}

/// The two folders plugins are read from, laid out like the Folders above them
/// on the Files tab: the name in a column of `name_width`, the path, and a button
/// that opens the folder.
pub fn folders(ui: &mut egui::Ui, theme: &Theme, name_width: f32) {
    let rows = [
        (
            t!("Bundled plugins"),
            super::bundled_dir(),
            t!("Plugins that come with LoriCAD."),
        ),
        (
            t!("Your plugins"),
            super::user_dir(),
            t!("Plugins you install are kept here. Install them from the Plugins tab."),
        ),
    ];
    for (n, (label, dir, note)) in rows.into_iter().enumerate() {
        let Some(dir) = dir else { continue };
        if n > 0 {
            ui.add_space(8.0);
        }
        ui.horizontal(|ui| {
            ui.add_sized(
                [name_width, ui.spacing().interact_size.y],
                egui::Label::new(label),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(dir.is_dir(), |ui| {
                    if widgets::secondary_button(ui, theme, &t!("Open folder")).clicked() {
                        let _ = crate::reveal::open_folder(&dir);
                    }
                });
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(dir.display().to_string())
                                .color(theme.colors.text_weak),
                        )
                        .truncate(),
                    )
                    .on_hover_text(dir.display().to_string());
                });
            });
        });
        ui.horizontal(|ui| {
            ui.add_space(name_width + ui.spacing().item_spacing.x);
            weak(ui, theme, &note);
        });
    }
}
