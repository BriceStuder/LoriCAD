//! The View tab: Navigate (Pan, Zoom Extents, Rotate View, Plan), Coordinates,
//! Drafting Aids and Palettes.

use loricad_ui::icons;
use loricad_ui::ribbon::{Column, Item, Panel, Tab};

pub(super) fn view() -> Tab {
    Tab {
        title: "View",
        panels: vec![
            Panel {
                title: "Navigate",
                columns: vec![
                    Column::Large(Item::new("view.pan", "Pan", icons::VIEW_PAN)),
                    Column::Large(Item::new(
                        "view.zoom_extents",
                        "Zoom Extents",
                        icons::VIEW_ZOOM_EXTENTS,
                    )),
                    Column::Stack(vec![
                        Item::new("view.rotate", "Rotate View", icons::VIEW_ROTATE),
                        Item::new("view.plan", "Plan", icons::VIEW_PLAN),
                    ]),
                ],
                ..Default::default()
            },
            Panel {
                title: "Coordinates",
                columns: vec![
                    Column::Large(Item::new("view.ccs", "Coordinate System", icons::VIEW_CCS)),
                    Column::Stack(vec![
                        Item::new("view.ccs_world", "World", icons::VIEW_CCS_WORLD),
                        Item::new("view.ccs_previous", "Previous", icons::VIEW_CCS_PREVIOUS),
                    ]),
                ],
                ..Default::default()
            },
            Panel {
                title: "Drafting Aids",
                columns: vec![Column::Stack(vec![
                    Item::new("view.grid", "Grid", icons::VIEW_GRID),
                    Item::new("view.snap", "Snap", icons::VIEW_SNAP),
                    Item::new("view.nav_gizmo", "Gizmo", icons::VIEW_NAV_GIZMO),
                ])],
                ..Default::default()
            },
            Panel {
                title: "Palettes",
                columns: vec![
                    Column::Large(Item::new(
                        "view.panel_properties",
                        "Properties",
                        icons::VIEW_PANEL_PROPERTIES,
                    )),
                    Column::Large(Item::new(
                        "view.panel_layers",
                        "Layer Properties",
                        icons::LAYER_PROPERTIES,
                    )),
                    Column::Large(Item::new(
                        "view.command_line",
                        "Command Line",
                        icons::VIEW_COMMAND_LINE,
                    )),
                    Column::Large(Item::new(
                        "view.assistant",
                        "Assistant",
                        icons::VIEW_ASSISTANT,
                    )),
                    Column::Large(Item::new(
                        "view.plugin_panels",
                        "Plugin Panels",
                        icons::VIEW_COMMAND_LINE,
                    )),
                    Column::Large(Item::new(
                        "view.reset_layout",
                        "Reset Layout",
                        icons::VIEW_RESET_LAYOUT,
                    )),
                    Column::Large(Item::new(
                        "view.bring_windows_back",
                        "Bring Windows Back",
                        icons::VIEW_BRING_WINDOWS_BACK,
                    )),
                ],
                ..Default::default()
            },
        ],
        contextual: false,
        collapse_first: vec![],
    }
}
