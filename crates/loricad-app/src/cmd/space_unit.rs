//! What one unit of the space being drawn in is, for the blocks made and
//! inserted there and the external references attached there. In model space it is the drawing's (`INSUNITS`). With the
//! setting "Layouts always in mm" (`LAYOUTMM` 1) it is a millimetre on every
//! layout, whatever the drawing's unit and the layout's page setup say.

use loricad_commands::{Cancelled, Editor};
use loricad_core::{BlockDef, Document, InsertUnits, LayoutId};

/// AutoCAD's `INSUNITS` code of the millimetre.
const MILLIMETRES: i64 = 4;

/// `settings.layouts_in_mm` as the command found it when it started.
#[derive(Clone, Copy, Debug, Default)]
pub struct LayoutsInMm(pub bool);

impl LayoutsInMm {
    pub fn of(ed: &Editor) -> Self {
        ed.context()
            .get::<Self>()
            .map_or_else(Self::default, |c| *c)
    }

    /// The unit of the space `doc` is being drawn in.
    pub fn unit(self, doc: &Document) -> InsertUnits {
        self.unit_in(doc, doc.active_layout())
    }

    /// The unit of `layout` of `doc`, or of model space for `None`.
    pub fn unit_in(self, doc: &Document, layout: Option<LayoutId>) -> InsertUnits {
        let drawing = doc.units().insert;
        if self.0 && layout.is_some() {
            InsertUnits::from_code(MILLIMETRES).unwrap_or(drawing)
        } else {
            drawing
        }
    }
}

/// The unit of the space being drawn in.
pub fn current(ed: &Editor) -> Result<InsertUnits, Cancelled> {
    let setting = LayoutsInMm::of(ed);
    ed.read(move |doc| setting.unit(doc))
}

/// How much `block` is scaled to keep its size in the space being drawn in,
/// on top of the scale chosen; 1 when either has no unit.
pub fn block_ratio(ed: &Editor, block: &BlockDef) -> Result<f64, Cancelled> {
    Ok(InsertUnits::ratio(block.unit, current(ed)?))
}

#[cfg(test)]
#[path = "space_unit_tests.rs"]
mod tests;
