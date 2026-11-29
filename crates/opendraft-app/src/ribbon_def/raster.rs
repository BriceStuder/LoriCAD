//! The Raster tab: the tools for placed pictures, after AutoCAD's Image
//! commands (`IMAGEATTACH`, `IMAGECLIP`, `IMAGEADJUST`, `TRANSPARENCY`,
//! `IMAGEFRAME`, `IMAGEQUALITY` and the Image Manager). The entity, its clip
//! and its display settings are built (see "Raster images" in
//! `docs/ARCHITECTURE.md`), and so is every command on the tab.

use opendraft_ui::icons;
use opendraft_ui::ribbon::{Column, Item, Panel, Tab};

pub(super) fn raster() -> Tab {
    Tab {
        title: "Raster",
        panels: vec![
            Panel {
                title: "Reference",
                columns: vec![
                    Column::Large(Item::new("raster.attach", "Attach", icons::RASTER_ATTACH)),
                    Column::Large(Item::new(
                        "raster.manager",
                        "Image Manager",
                        icons::RASTER_MANAGER,
                    )),
                ],
                ..Default::default()
            },
            Panel {
                title: "Edit",
                columns: vec![
                    Column::Large(Item::new("raster.clip", "Clip", icons::RASTER_CLIP)),
                    Column::Large(Item::new("raster.adjust", "Adjust", icons::RASTER_ADJUST)),
                    Column::Large(Item::new(
                        "raster.transparency",
                        "Transparency",
                        icons::RASTER_TRANSPARENCY,
                    )),
                ],
                ..Default::default()
            },
            Panel {
                title: "Correct",
                columns: vec![
                    Column::Large(Item::new("modify.align", "Align", icons::RASTER_ALIGN)),
                    Column::Large(Item::new("modify.scale", "Scale", icons::MODIFY_SCALE)),
                ],
                ..Default::default()
            },
            Panel {
                title: "Clean Up",
                columns: vec![
                    Column::Large(Item::new(
                        "raster.despeckle",
                        "Despeckle",
                        icons::RASTER_DESPECKLE,
                    )),
                    Column::Large(Item::new("raster.invert", "Invert", icons::RASTER_INVERT)),
                    Column::Large(Item::new(
                        "raster.threshold",
                        "Threshold",
                        icons::RASTER_THRESHOLD,
                    )),
                    Column::Large(Item::new("raster.erase", "Erase", icons::RASTER_ERASE)),
                    Column::Large(Item::new("raster.deskew", "Deskew", icons::RASTER_DESKEW)),
                ],
                ..Default::default()
            },
            Panel {
                title: "Vectorize",
                columns: vec![Column::Large(Item::new(
                    "raster.trace",
                    "Trace",
                    icons::RASTER_TRACE,
                ))],
                ..Default::default()
            },
            Panel {
                title: "Display",
                columns: vec![
                    Column::Large(Item::new("raster.frame", "Frame", icons::RASTER_FRAME)),
                    Column::Large(Item::new(
                        "raster.quality",
                        "Quality",
                        icons::RASTER_QUALITY,
                    )),
                ],
                ..Default::default()
            },
        ],
        contextual: false,
        collapse_first: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::build_registry;
    use crate::ribbon_def::commands;

    #[test]
    fn every_raster_item_runs_a_registered_command() {
        let registry = build_registry();
        for id in commands(&raster()) {
            assert!(registry.get(id).is_some(), "{id} is not registered");
        }
    }

    #[test]
    fn the_raster_tab_is_an_ordinary_tab_with_its_panels() {
        let tab = raster();
        assert!(!tab.contextual);
        let titles: Vec<&str> = tab.panels.iter().map(|p| p.title).collect();
        assert_eq!(
            titles,
            [
                "Reference",
                "Edit",
                "Correct",
                "Clean Up",
                "Vectorize",
                "Display"
            ]
        );
    }
}
