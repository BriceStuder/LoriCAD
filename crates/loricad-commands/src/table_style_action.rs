//! Undoable editing of the table styles saved in the drawing.

use loricad_core::{Document, Entity, EntityId, TableStyle};

use crate::{Action, Changes};

/// Replace the table styles and the current one, and optionally restyle the
/// tables in one of them. Applying and reverting both swap.
pub struct SetTableStyles {
    name: String,
    styles: Vec<TableStyle>,
    current: String,
    /// The style the tables to restyle are in now, and what it becomes.
    restyle: Option<(String, TableStyle)>,
    /// The tables to swap: found on the first apply, then the other state.
    tables: Option<Vec<(EntityId, Entity)>>,
}

impl SetTableStyles {
    pub fn new(name: impl Into<String>, styles: Vec<TableStyle>, current: String) -> Self {
        Self {
            name: name.into(),
            styles,
            current,
            restyle: None,
            tables: Some(Vec::new()),
        }
    }

    /// Also give the tables now in the style called `old` the style `new`
    /// (its name too, when it was renamed).
    pub fn restyling(mut self, old: impl Into<String>, new: TableStyle) -> Self {
        self.restyle = Some((old.into(), new));
        self.tables = None;
        self
    }
}

impl Action for SetTableStyles {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn apply(&mut self, doc: &mut Document) {
        if let (None, Some((old, new))) = (&self.tables, &self.restyle) {
            self.tables = Some(doc.restyled_tables(old, new));
        }
        let swap = self.tables.take().unwrap_or_default();
        let ids: Vec<EntityId> = swap.iter().map(|(id, _)| *id).collect();
        let old = doc.replace_many(swap);
        self.tables = Some(
            ids.into_iter()
                .zip(old)
                .filter_map(|(id, e)| Some((id, e?)))
                .collect(),
        );
        let (styles, current) =
            doc.set_table_styles(std::mem::take(&mut self.styles), &self.current);
        self.styles = styles;
        self.current = current;
    }

    fn revert(&mut self, doc: &mut Document) {
        self.apply(doc);
    }

    fn changes(&self) -> Changes {
        Changes::changed(self.tables.iter().flatten().map(|(id, _)| *id).collect())
    }
}
