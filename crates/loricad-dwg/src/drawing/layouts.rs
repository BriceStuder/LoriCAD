//! The tabs of a drawing: each paper space with its layout's settings.

use super::entities_of;
use crate::error::DwgError;
use crate::handles::DwgHandle;
use crate::layout::DwgLayout;
use crate::pass::{Pass, Stored};
use crate::report::ImportReport;
use crate::tables::BlockData;

pub(super) fn is_sheet(block: &BlockData) -> bool {
    block.name.to_ascii_lowercase().starts_with("*paper_space")
}

/// Every tab in order. A file before R2000 has one paper space and no layout
/// objects; it makes a tab only when something is on it, the size of the
/// paper space's limits.
pub(super) fn collect(
    pass: &Pass,
    model: &BlockData,
    paper_limits: [[f64; 2]; 2],
    report: &mut ImportReport,
) -> Result<Vec<DwgLayout>, DwgError> {
    let layout_of = |b: &BlockData| b.layout.and_then(|h| pass.layouts.get(&h)).cloned();
    let mut layouts: Vec<DwgLayout> = layout_of(model)
        .map(|layout| DwgLayout {
            is_model: true,
            ..layout
        })
        .into_iter()
        .collect();
    for block in pass.blocks.values().filter(|b| is_sheet(b)) {
        let (handles, frozen) = drawn(&block.entities, pass);
        let known = layout_of(block);
        if known.is_none() && handles.is_empty() {
            continue;
        }
        layouts.push(DwgLayout {
            frozen,
            entities: entities_of(&handles, pass, report)?,
            ..known.unwrap_or_else(|| DwgLayout {
                limits: paper_limits,
                ..DwgLayout::default()
            })
        });
    }
    layouts.sort_by_key(|l| (!l.is_model, l.tab));
    Ok(layouts)
}

/// What is drawn on a sheet: all it owns but the viewport AutoCAD keeps for the
/// sheet itself, which is no window; and the layers frozen in that one.
fn drawn(handles: &[DwgHandle], pass: &Pass) -> (Vec<DwgHandle>, Vec<DwgHandle>) {
    let (own, frozen) = own_viewport(handles, pass).unzip();
    let handles = handles
        .iter()
        .filter(|h| {
            Some(**h) != own && (pass.records.contains_key(h) || pass.others.contains_key(h))
        })
        .copied()
        .collect();
    (handles, frozen.unwrap_or_default())
}

/// The sheet's own viewport is its first one, when that shows the sheet as it
/// is; one that did not read is taken for it too.
fn own_viewport(handles: &[DwgHandle], pass: &Pass) -> Option<(DwgHandle, Vec<DwgHandle>)> {
    let first = |h: &DwgHandle| {
        let unread = pass
            .others
            .get(h)
            .is_some_and(|n| n.starts_with("VIEWPORT"));
        match pass.records.get(h).map(|r| &r.stored) {
            Some(Stored::Viewport(d)) => Some((*h, Some(&d.viewport))),
            _ => unread.then_some((*h, None)),
        }
    };
    match handles.iter().find_map(first)? {
        (handle, None) => Some((handle, Vec::new())),
        (handle, Some(v)) => v.shows_the_sheet().then(|| (handle, v.frozen.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::DwgVersion;

    const A3: [[f64; 2]; 2] = [[0.0; 2], [420.0, 297.0]];

    fn sheet(layout: Option<DwgHandle>, entities: Vec<DwgHandle>) -> BlockData {
        BlockData {
            name: "*Paper_Space".into(),
            anonymous: true,
            is_xref: false,
            overlaid: false,
            unloaded: false,
            path: String::new(),
            base: [0.0; 3],
            description: String::new(),
            entities,
            layout,
        }
    }

    fn model() -> BlockData {
        BlockData {
            name: "*Model_Space".into(),
            ..sheet(Some(DwgHandle(9)), Vec::new())
        }
    }

    /// A viewport on layer 0 that shows `view_height` of the model in 287 mm,
    /// and freezes that layer.
    fn viewport(view_height: f64) -> crate::pass::Record {
        let viewport = crate::DwgViewport {
            center: [210.0, 148.5],
            width: 400.0,
            height: 287.0,
            view_center: [210.0, 148.5],
            view_height,
            frozen: vec![DwgHandle(0x10)],
            ..crate::DwgViewport::default()
        };
        crate::pass::Record {
            look: crate::drawing::tests::look(),
            stored: Stored::Viewport(Box::new(crate::viewport::ViewportData {
                viewport,
                state: None,
            })),
        }
    }

    fn named(name: &str, tab: u32) -> DwgLayout {
        DwgLayout {
            name: name.into(),
            tab,
            ..DwgLayout::default()
        }
    }

    #[test]
    fn tabs_come_in_order_and_the_first_viewport_is_the_sheet() {
        let mut pass = crate::drawing::tests::pass();
        pass.layouts.insert(DwgHandle(7), named("B", 2));
        pass.layouts.insert(DwgHandle(8), named("A", 1));
        pass.layouts.insert(DwgHandle(9), named("Model", 0));
        pass.records.insert(DwgHandle(1), viewport(287.0));
        pass.records.insert(DwgHandle(2), viewport(19000.0));
        pass.blocks.insert(
            DwgHandle(0x20),
            sheet(Some(DwgHandle(7)), vec![DwgHandle(1), DwgHandle(2)]),
        );
        pass.blocks
            .insert(DwgHandle(0x21), sheet(Some(DwgHandle(8)), Vec::new()));
        let mut report = ImportReport::new(DwgVersion::R2010);
        let tabs = collect(&pass, &model(), A3, &mut report).unwrap();
        let names: Vec<_> = tabs.iter().map(|l| (l.name.as_str(), l.is_model)).collect();
        assert_eq!(names, [("Model", true), ("A", false), ("B", false)]);
        let on = |tab: &DwgLayout| tab.entities.iter().map(|e| e.handle.0).collect::<Vec<_>>();
        assert_eq!((on(&tabs[1]), on(&tabs[2])), (vec![], vec![2]));
        assert_eq!(tabs[2].frozen, [DwgHandle(0x10)]);
        assert!(report.skipped.is_empty());
    }

    #[test]
    fn a_first_viewport_that_shows_the_model_is_a_window() {
        let mut pass = Pass::default();
        pass.records.insert(DwgHandle(1), viewport(19000.0));
        pass.others
            .insert(DwgHandle(2), "VIEWPORT (unreadable)".into());
        let all = [DwgHandle(1), DwgHandle(2)];
        assert_eq!(drawn(&all, &pass), (all.to_vec(), Vec::new()));
        // One that did not read is the sheet's own when it comes first.
        let turned = [DwgHandle(2), DwgHandle(1)];
        assert_eq!(drawn(&turned, &pass).0, [DwgHandle(1)]);
    }

    #[test]
    fn a_paper_space_with_no_layout_is_a_tab_only_when_used() {
        let mut pass = Pass::default();
        pass.others.insert(DwgHandle(1), "VIEWPORT".into());
        pass.others.insert(DwgHandle(2), "SOLID".into());
        let mut report = ImportReport::new(DwgVersion::R14);
        let space = |entities| sheet(None, entities);
        pass.blocks
            .insert(DwgHandle(0x20), space(vec![DwgHandle(1)]));
        assert!(collect(&pass, &model(), A3, &mut report)
            .unwrap()
            .is_empty());
        pass.blocks
            .insert(DwgHandle(0x20), space(vec![DwgHandle(1), DwgHandle(2)]));
        let tabs = collect(&pass, &model(), A3, &mut report).unwrap();
        assert_eq!((tabs.len(), tabs[0].limits), (1, A3));
    }
}
