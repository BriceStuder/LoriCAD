//! Placing what a DWG draws, in the model and on the sheets of its layouts.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use loricad_core::{Document, LayerId, Layout, PlotSettings};
use loricad_dwg::{DwgEntity, DwgHandle, DwgLayout, DwgPlotSettings, Shape};

use super::super::attribute;
use super::super::dimstyle::DimStyles;
use super::super::groups::MemberMap;
use super::super::text::Styles;
use super::super::warnings::Notes;
use super::viewports::{self, Outlines};
use super::{attributes, item_with};
use crate::block_import::{ImportedBlocks, Item};
use crate::layout_import::{self, sheet_size, Parsed, DEFAULT_SHEET};
use crate::FileError;

/// Adds entities to the space that is current in the document.
pub(super) struct Placer<'a> {
    pub layers: &'a HashMap<DwgHandle, LayerId>,
    pub styles: &'a Styles,
    pub dim_styles: &'a DimStyles,
    pub xrefs: &'a HashSet<DwgHandle>,
    pub blocks: ImportedBlocks<DwgHandle>,
    pub members: MemberMap,
    pub cancelled: &'a AtomicBool,
}

impl Placer<'_> {
    pub fn add(
        &mut self,
        entities: &[DwgEntity],
        document: &mut Document,
        notes: &mut Notes,
    ) -> Result<(), FileError> {
        let mut outlines = Outlines::of(entities);
        for (n, e) in entities.iter().enumerate() {
            if n % 1024 == 0 && self.cancelled.load(Ordering::Relaxed) {
                return Err(FileError::Cancelled);
            }
            let attrs = attributes(e, self.layers, document, &mut notes.linetypes)?;
            notes.bad_text += attribute::dropped(&e.shape, self.styles);
            let made = match &e.shape {
                Shape::Viewport(v) if document.active_layout().is_some() => {
                    viewports::entity(v, self.layers, notes).map(Item::Entity)
                }
                shape => item_with(shape, self.styles, self.dim_styles, self.xrefs),
            };
            let entity = match made.map(|made| attribute::numbered(made, document)) {
                Ok(Item::Entity(entity)) => Some(entity),
                Ok(Item::Insert(insert)) => self.blocks.insert(insert),
                Err(why) => {
                    notes.refused(why);
                    None
                }
            };
            if let Some(entity) = entity {
                let id = document.add_with(entity, attrs);
                self.members.insert(e.handle, id);
                outlines.insert(e.handle, id);
            }
        }
        outlines.clip(document, notes);
        Ok(())
    }

    /// The layouts in the order of their tabs, each with what is on its
    /// sheet, and the Model tab's plot settings.
    pub fn add_layouts(
        &mut self,
        tabs: &[DwgLayout],
        document: &mut Document,
        notes: &mut Notes,
    ) -> Result<(), FileError> {
        let mut layouts: Vec<Layout> = Vec::new();
        for tab in tabs {
            let ((width, height), plot, unsupported) = page(tab);
            notes.bad_plot_settings += usize::from(unsupported);
            if tab.is_model {
                document.set_model_plot(plot);
                continue;
            }
            let name = layout_import::name(&tab.name, layouts.len(), |name| {
                let name = name.to_lowercase();
                layouts.iter().any(|l| l.name.to_lowercase() == name)
            });
            let id = document.allocate_layout_id();
            layouts.push(Layout {
                id,
                name,
                width,
                height,
                plot,
                paper_frozen: viewports::frozen(&tab.frozen, self.layers),
            });
            document.set_active_layout(Some(id));
            self.add(&tab.entities, document, notes)?;
        }
        document.set_active_layout(None);
        document.set_layouts(layouts);
        Ok(())
    }
}

/// A tab's sheet and plot settings, and whether something in them was
/// replaced.
fn page(tab: &DwgLayout) -> ((f64, f64), PlotSettings, bool) {
    let finite = |v: f64| Some(v).filter(|v| v.is_finite());
    let paper = tab.plot.as_ref().map_or([None; 2], |p| p.paper.map(finite));
    let [[x0, y0], [x1, y1]] = tab.limits;
    let size = sheet_size(paper, [x0, y0, x1, y1].map(finite)).unwrap_or(DEFAULT_SHEET);
    let parsed = tab.plot.as_ref().map(parsed).unwrap_or_default();
    let (plot, unsupported) = parsed.finish(size.0, size.1);
    (size, plot, unsupported)
}

fn parsed(p: &DwgPlotSettings) -> Parsed {
    let finite = |v: f64| Some(v).filter(|v| v.is_finite());
    let code = |v: u16| Some(i64::from(v));
    let [first, second] = p.window;
    Parsed {
        device: Some(p.device.clone()),
        media: Some(p.media.clone()),
        view: p.view.clone(),
        margins: p.margins.map(finite),
        origin: p.origin.map(finite),
        window: [first[0], first[1], second[0], second[1]].map(finite),
        custom_scale: p.custom_scale.map(finite),
        raw_flags: code(p.flags),
        units: code(p.units),
        rotation: code(p.rotation),
        area: code(p.area),
        style_sheet: Some(p.style_sheet.clone()),
        standard_scale: code(p.standard_scale),
        shade_mode: p.shade.and_then(|s| code(s[0])),
        shade_resolution: p.shade.and_then(|s| code(s[1])),
        shade_dpi: p.shade.and_then(|s| code(s[2])),
        standard_value: finite(p.standard_value),
        image_origin: p.image_origin.map(finite),
        shade_handle: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_without_settings_is_an_a4_sheet() {
        let (size, plot, unsupported) = page(&DwgLayout::default());
        assert_eq!(size, DEFAULT_SHEET);
        assert!(plot.is_valid() && !unsupported);
    }

    #[test]
    fn a_page_keeps_its_paper_and_margins() {
        let tab = DwgLayout {
            plot: Some(DwgPlotSettings {
                paper: [420.0, 297.0],
                margins: [5.0, 6.0, 7.0, 8.0],
                units: 1,
                area: 5,
                custom_scale: [1.0, 1.0],
                standard_scale: 16,
                standard_value: 1.0,
                ..DwgPlotSettings::default()
            }),
            ..DwgLayout::default()
        };
        let (size, plot, unsupported) = page(&tab);
        assert_eq!(size, (420.0, 297.0));
        assert_eq!(plot.margins_mm, [5.0, 6.0, 7.0, 8.0]);
        assert!(!unsupported);
    }
}
