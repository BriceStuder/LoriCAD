//! Undoable editing of the table styles saved in the drawing.

use loricad_core::Document;
use loricad_core::TableStyle;

use crate::{Action, Changes};

/// Replace the table styles and the current one. Applying and reverting
/// both swap.
pub struct SetTableStyles {
    name: String,
    styles: Vec<TableStyle>,
    current: String,
}

impl SetTableStyles {
    pub fn new(name: impl Into<String>, styles: Vec<TableStyle>, current: String) -> Self {
        Self {
            name: name.into(),
            styles,
            current,
        }
    }
}

impl Action for SetTableStyles {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn apply(&mut self, doc: &mut Document) {
        let (styles, current) =
            doc.set_table_styles(std::mem::take(&mut self.styles), &self.current);
        self.styles = styles;
        self.current = current;
    }

    fn revert(&mut self, doc: &mut Document) {
        self.apply(doc);
    }

    fn changes(&self) -> Changes {
        Changes::default()
    }
}
