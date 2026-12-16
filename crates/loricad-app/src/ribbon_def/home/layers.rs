//! The Home tab's Layers panel.

use loricad_ui::icons;
use loricad_ui::ribbon::{Cell, Column, Panel};

use super::{button, icon, item, LAYER_LIST, LAYER_LIST_W};

pub(super) fn layers() -> Panel {
    Panel {
        title: "Layers",
        columns: vec![
            Column::Large(item(
                "layer.properties",
                "Layer Properties",
                icons::LAYER_PROPERTIES,
            )),
            Column::Rows(vec![
                vec![Cell::Slot {
                    id: LAYER_LIST,
                    width: LAYER_LIST_W,
                }],
                vec![
                    icon("layer.hide", "Off", icons::LAYER_HIDE),
                    icon("layer.isolate", "Isolate", icons::LAYER_ISOLATE),
                    icon("layer.freeze", "Freeze", icons::LAYER_FREEZE),
                    icon("layer.lock", "Lock", icons::LAYER_LOCK),
                    button(
                        "layer.make_current",
                        "Make Current",
                        icons::LAYER_MAKE_CURRENT,
                    ),
                ],
                vec![
                    icon("layer.show", "Turn All Layers On", icons::LAYER_SHOW),
                    icon("layer.unisolate", "Unisolate", icons::LAYER_UNISOLATE),
                    icon("layer.thaw_all", "Thaw All Layers", icons::LAYER_THAW_ALL),
                    icon("layer.unlock", "Unlock", icons::LAYER_UNLOCK),
                    button("layer.match", "Match Layer", icons::LAYER_MATCH),
                ],
            ]),
        ],
        extra: vec![item("layer.states", "Layer States", icons::LAYER_STATES)],
        launcher: Some(item(
            "layer.properties",
            "Layer Properties",
            icons::LAYER_PROPERTIES,
        )),
    }
}
