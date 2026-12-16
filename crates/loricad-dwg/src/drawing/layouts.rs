//! The tabs of a drawing: each paper space with its layout's settings.

use super::entities_of;
use crate::error::DwgError;
use crate::handles::DwgHandle;
use crate::layout::DwgLayout;
use crate::pass::Pass;
use crate::report::ImportReport;
use crate::tables::BlockData;

pub(super) fn is_sheet(block: &BlockData) -> bool {
    block.name.to_ascii_lowercase().starts_with("*paper_space")
}

/// Every tab in order. A file before R2000 has one paper space and no layout
/// objects; it makes a tab only when something is on it.
pub(super) fn collect(
    pass: &Pass,
    model: &BlockData,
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
        let handles = drawn(&block.entities, pass);
        let known = layout_of(block);
        if known.is_none() && handles.is_empty() {
            continue;
        }
        layouts.push(DwgLayout {
            entities: entities_of(&handles, pass, report)?,
            ..known.unwrap_or_default()
        });
    }
    layouts.sort_by_key(|l| (!l.is_model, l.tab));
    Ok(layouts)
}

/// What is drawn on a sheet: all it owns but its first viewport, which stands
/// for the sheet itself and is no window.
fn drawn(handles: &[DwgHandle], pass: &Pass) -> Vec<DwgHandle> {
    let is_viewport = |h: &DwgHandle| pass.others.get(h).is_some_and(|n| n == "VIEWPORT");
    let sheet = handles.iter().position(is_viewport);
    handles
        .iter()
        .enumerate()
        .filter(|(at, h)| {
            Some(*at) != sheet && (pass.records.contains_key(h) || pass.others.contains_key(h))
        })
        .map(|(_, h)| *h)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::DwgVersion;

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

    fn named(name: &str, tab: u32) -> DwgLayout {
        DwgLayout {
            name: name.into(),
            tab,
            ..DwgLayout::default()
        }
    }

    #[test]
    fn tabs_come_in_order_and_the_first_viewport_is_the_sheet() {
        let mut pass = Pass::default();
        pass.layouts.insert(DwgHandle(7), named("B", 2));
        pass.layouts.insert(DwgHandle(8), named("A", 1));
        pass.layouts.insert(DwgHandle(9), named("Model", 0));
        for h in [1, 2] {
            pass.others.insert(DwgHandle(h), "VIEWPORT".into());
        }
        pass.blocks.insert(
            DwgHandle(0x20),
            sheet(Some(DwgHandle(7)), vec![DwgHandle(1), DwgHandle(2)]),
        );
        pass.blocks
            .insert(DwgHandle(0x21), sheet(Some(DwgHandle(8)), Vec::new()));
        let mut report = ImportReport::new(DwgVersion::R2010);
        let tabs = collect(&pass, &model(), &mut report).unwrap();
        let names: Vec<_> = tabs.iter().map(|l| (l.name.as_str(), l.is_model)).collect();
        assert_eq!(names, [("Model", true), ("A", false), ("B", false)]);
        assert_eq!(report.skipped_total(), 1);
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
        assert!(collect(&pass, &model(), &mut report).unwrap().is_empty());
        pass.blocks
            .insert(DwgHandle(0x20), space(vec![DwgHandle(1), DwgHandle(2)]));
        assert_eq!(collect(&pass, &model(), &mut report).unwrap().len(), 1);
    }
}
