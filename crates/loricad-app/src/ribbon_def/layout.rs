//! The contextual Layout tab, shown after the usual tabs while a layout is on
//! screen. Its panels follow AutoCAD 2020's Layout tab as far as the commands
//! exist: Layout (New, Page Setup, and Plot, which AutoCAD keeps on its Output
//! tab, a tab this ribbon does not have) and Layout Viewports (Rectangular,
//! Polygonal and Object, which AutoCAD folds into one drop-down button and
//! this tab shows side by side, Clip and Remove Clipping, the list of viewport
//! scales, which AutoCAD has in its status bar, Lock and the viewport layers).
//! Display is LoriCAD's own: the Light Paper toggle (`canvas_style.rs`). It
//! never takes the focus (see the module notes in `ribbon_def.rs`).

use loricad_ui::icons;
use loricad_ui::ribbon::{Cell, Column, Item, Panel, Tab};

/// The title of the contextual tab shown while a layout is open.
pub const LAYOUT_TAB: &str = "Layout";
/// The list of viewport scales, drawn by the app in its slot.
pub const VIEWPORT_SCALE: &str = "viewport.scale";

pub(super) fn layout() -> Tab {
    Tab {
        title: LAYOUT_TAB,
        panels: vec![
            Panel {
                title: "Layout",
                columns: vec![
                    Column::Large(Item::new("layout.new", "New", icons::LAYOUT_NEW)),
                    Column::Large(Item::new(
                        "layout.page_setup",
                        "Page Setup",
                        icons::LAYOUT_PAGE_SETUP,
                    )),
                    Column::Large(Item::new("file.plot", "Plot", icons::FILE_PLOT)),
                ],
                ..Default::default()
            },
            Panel {
                title: "Layout Viewports",
                columns: vec![
                    Column::Large(Item::new(
                        "layout.mview",
                        "Rectangular",
                        icons::LAYOUT_MVIEW,
                    )),
                    Column::Large(Item::new(
                        "layout.mview_polygonal",
                        "Polygonal",
                        icons::LAYOUT_MVIEW_POLYGONAL,
                    )),
                    Column::Large(Item::new(
                        "layout.mview_object",
                        "viewport: Object",
                        icons::LAYOUT_MVIEW_OBJECT,
                    )),
                    Column::Large(Item::new(
                        "layout.vpclip",
                        "viewport: Clip",
                        icons::LAYOUT_VPCLIP,
                    )),
                    Column::Large(Item::new(
                        "layout.vpclip_delete",
                        "Remove Clipping",
                        icons::LAYOUT_VPCLIP_DELETE,
                    )),
                    Column::Rows(vec![
                        vec![Cell::Slot {
                            id: VIEWPORT_SCALE,
                            width: 140.0,
                        }],
                        vec![Cell::Button(Item::new(
                            "layout.vplock",
                            "Lock",
                            icons::LAYOUT_VPLOCK,
                        ))],
                        vec![Cell::Button(Item::new(
                            "layout.vplayer",
                            "Viewport Layers",
                            icons::LAYOUT_VPLAYER,
                        ))],
                    ]),
                ],
                ..Default::default()
            },
            Panel {
                title: "Display",
                columns: vec![Column::Large(Item::new(
                    "view.layout_paper",
                    "Light Paper",
                    icons::VIEW_LAYOUT_PAPER,
                ))],
                ..Default::default()
            },
        ],
        contextual: true,
        collapse_first: vec![],
    }
}
