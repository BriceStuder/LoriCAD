//! The Raster tab: the tools for placed pictures, after AutoCAD's Image
//! commands (`IMAGEATTACH`, `IMAGECLIP`, `IMAGEADJUST`, `TRANSPARENCY`,
//! `IMAGEFRAME`, `IMAGEQUALITY` and the Image Manager). The entity, its clip
//! and its display settings are built (see "Raster images" in
//! `docs/ARCHITECTURE.md`); the commands are not, so every item shows dimmed
//! until its command lands. Take its id off `NOT_BUILT` below when it does.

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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::build_registry;
    use crate::ribbon_def::commands;

    /// The Raster items whose commands are not built yet; they show dimmed.
    const NOT_BUILT: &[&str] = &[
        "raster.attach",
        "raster.manager",
        "raster.clip",
        "raster.adjust",
        "raster.transparency",
        "raster.frame",
        "raster.quality",
    ];

    #[test]
    fn every_raster_item_runs_a_command_or_waits_for_one() {
        let registry = build_registry();
        let ids = commands(&raster());
        for id in &ids {
            let built = registry.get(id).is_some();
            let waiting = NOT_BUILT.contains(id);
            assert!(
                built != waiting,
                "{id}: registered {built}, listed {waiting}"
            );
        }
        for id in NOT_BUILT {
            assert!(ids.contains(id), "{id} is not on the Raster tab");
        }
    }

    #[test]
    fn the_raster_tab_is_an_ordinary_tab_with_its_panels() {
        let tab = raster();
        assert!(!tab.contextual);
        let titles: Vec<&str> = tab.panels.iter().map(|p| p.title).collect();
        assert_eq!(titles, ["Reference", "Edit", "Display"]);
    }
}
