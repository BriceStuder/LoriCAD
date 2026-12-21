//! What the File menu lists: its left rows, and the choices in their panes.

use loricad_ui::{icons, key};

/// A command offered in a pane, with what it does.
#[derive(PartialEq, Eq)]
pub(super) struct Choice {
    pub id: &'static str,
    pub detail: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Pane {
    /// Nothing: hovering the row leaves the pane as it was.
    Keep,
    Recent,
    /// New drawing, then the templates.
    New,
    Choices(&'static [Choice]),
}

/// A row of the left column.
pub(super) struct Entry {
    /// What a click on the row runs. With none, a click opens its pane.
    pub run: Option<&'static str>,
    /// The row's label when it runs nothing (otherwise the command's label).
    pub label: &'static str,
    pub icon: char,
    pub pane: Pane,
    /// The heading over its pane.
    pub heading: &'static str,
}

impl Entry {
    pub(super) fn opens_pane(&self) -> bool {
        self.pane != Pane::Keep
    }
}

pub(super) const fn runs(
    id: &'static str,
    label: &'static str,
    icon: char,
    pane: Pane,
    heading: &'static str,
) -> Entry {
    Entry {
        run: Some(id),
        label,
        icon,
        pane,
        heading,
    }
}

pub(super) const SAVE_AS: &[Choice] = &[
    Choice {
        id: "file.save_as",
        detail: key!("Save a copy under a new name"),
    },
    Choice {
        id: "file.save_template",
        detail: key!("Keep it as a starting point for new drawings"),
    },
];

pub(super) const EXPORT: &[Choice] = &[
    Choice {
        id: "file.export_dxf",
        detail: key!("Write the drawing as a DXF file"),
    },
    Choice {
        id: "file.export_dxf_r12",
        detail: key!("Plain geometry, for old software and machines"),
    },
];

pub(super) const PRINT: &[Choice] = &[
    Choice {
        id: "file.plot",
        detail: key!("Plot the drawing or a layout"),
    },
    Choice {
        id: "file.plot_preview",
        detail: key!("See the sheet before it prints"),
    },
    Choice {
        id: "layout.page_setup",
        detail: key!("Paper, scale and plot area"),
    },
];

/// The left column, top to bottom. From [`APP_ROWS`] on, the rows sit at the
/// foot of the column, under a divider.
pub(super) const ENTRIES: [Entry; 11] = [
    runs(
        "file.new",
        key!("New"),
        icons::FILE_NEW,
        Pane::New,
        key!("New"),
    ),
    runs(
        "file.open",
        key!("Open"),
        icons::FILE_OPEN,
        Pane::Recent,
        key!("Recent drawings"),
    ),
    runs("file.save", key!("Save"), icons::FILE_SAVE, Pane::Keep, ""),
    runs(
        "file.save_as",
        key!("Save As"),
        icons::FILE_MENU_SAVE_AS,
        Pane::Choices(SAVE_AS),
        key!("Save a copy"),
    ),
    Entry {
        run: None,
        label: key!("Export"),
        icon: icons::FILE_MENU_EXPORT,
        pane: Pane::Choices(EXPORT),
        heading: key!("Export"),
    },
    runs(
        "file.plot",
        key!("Plot"),
        icons::FILE_PLOT,
        Pane::Choices(PRINT),
        key!("Plot"),
    ),
    runs(
        "file.close",
        key!("Close Drawing"),
        icons::FILE_MENU_CLOSE,
        Pane::Keep,
        "",
    ),
    runs(
        "format.units",
        key!("Units"),
        icons::FORMAT_UNITS,
        Pane::Keep,
        "",
    ),
    runs(
        "manage.settings",
        key!("Settings"),
        icons::MANAGE_SETTINGS,
        Pane::Keep,
        "",
    ),
    runs(
        "manage.crash_log",
        key!("Crash log"),
        icons::FILE_MENU_CRASH_LOG,
        Pane::Keep,
        "",
    ),
    runs(
        "file.exit",
        key!("Exit"),
        icons::FILE_MENU_EXIT,
        Pane::Keep,
        "",
    ),
];
pub(super) const APP_ROWS: usize = 7;
/// The row whose pane shows when the menu opens: Open, with the recent files.
pub(super) const OPEN_ROW: usize = 1;

pub(super) const LEFT_W: f32 = 264.0;
pub(super) const PANE_W: f32 = 360.0;
pub(super) const PAD: f32 = 6.0;
pub(super) const ROW_H: f32 = 34.0;
pub(super) const DIVIDER_H: f32 = 9.0;
pub(super) const HEAD_H: f32 = 34.0;
pub(super) const RECENT_H: f32 = 42.0;
pub(super) const CHOICE_H: f32 = 50.0;
/// Recent drawings shown before the pane scrolls.
pub(super) const RECENT_SHOWN: usize = 8;
/// How long the pointer rests on a row before its pane opens, so that moving
/// across other rows on the way to the pane does not change it.
pub(super) const DWELL: f64 = 0.15;
pub(super) const ICON: f32 = 16.0;
