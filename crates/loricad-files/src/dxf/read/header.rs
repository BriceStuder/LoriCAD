//! The HEADER section: what it sets as it is read, and the current layer it
//! names, which waits for the layers.

use super::{decode, Importer, Record};
use crate::dxf::{current_layer, header};

fn groups(section: &Record) -> impl Iterator<Item = (i32, &str)> + Clone {
    section.groups.iter().map(|g| (g.code, g.value.as_str()))
}

impl Importer {
    /// Apply the HEADER section's record. Returns whether `$MEASUREMENT`
    /// disagreed with the drawing's unit and was replaced.
    pub(super) fn header(&mut self, section: &Record) -> bool {
        let applied = header::apply(groups(section), &mut self.document);
        self.tilted_ccs += usize::from(applied.tilted);
        applied.measurement_corrected
    }

    /// Make the layer the header names (`$CLAYER`) current, once the layers
    /// and external references are read. Layer 0 stays current when the file
    /// names none, or one it does not have, a frozen one or one that belongs
    /// to an external reference.
    pub(super) fn read_current_layer(&mut self, records: &[Record]) {
        let named = records
            .iter()
            .filter(|r| r.name == "SECTION" && r.text(2) == Some("HEADER"))
            .find_map(|r| current_layer::name_in(groups(r)));
        let Some(&id) = named.and_then(|n| self.layers.get(&decode(n).to_lowercase())) else {
            return;
        };
        let frozen = self.document.layer(id).is_none_or(|l| l.frozen);
        if !frozen && !self.blocks.dependent_layers.contains(&id.0) {
            self.document.set_current_layer(id);
        }
    }
}
