//! Table styles (TABLESTYLE): what a new table starts with: its text style
//! and height and the size of its rows and columns. They belong to the
//! drawing. A table names the style it is in; changing that style gives the
//! table its text style and height (not its row and column sizes, which are
//! the table's own once drawn).

use crate::{CellStyle, Document, Entity, EntityId, Table, TextStyleId};

/// The name of the style every drawing has and that cannot be removed.
pub const STANDARD: &str = "Standard";

#[derive(Clone, Debug, PartialEq)]
pub struct TableStyle {
    pub name: String,
    pub text_style: TextStyleId,
    pub text_height: f64,
    pub row_height: f64,
    pub column_width: f64,
    /// The data, title and header cell styles, in that order (see
    /// [`RowKind`](crate::RowKind)).
    pub cells: [CellStyle; 3],
    /// The first row is a data row, not a title.
    pub title_suppressed: bool,
    /// The row after the title is a data row, not a header.
    pub header_suppressed: bool,
}

impl TableStyle {
    pub fn standard() -> Self {
        Self {
            name: STANDARD.to_owned(),
            text_style: TextStyleId::STANDARD,
            text_height: 2.5,
            row_height: 8.0,
            column_width: 30.0,
            cells: [CellStyle::default(); 3],
            title_suppressed: false,
            header_suppressed: false,
        }
    }

    /// `table` in this style: its name, text style, text height and the
    /// fills of its rows. The sizes of its rows and columns stay as they are.
    pub fn applied_to(&self, table: &Table) -> Table {
        Table {
            style: self.name.clone(),
            text_style: self.text_style,
            text_height: self.text_height,
            fills: self.fills_for(table),
            borders: self.borders_for(),
            ..table.clone()
        }
    }

    /// Whether the sizes can be drawn with.
    pub fn is_valid(&self) -> bool {
        [self.text_height, self.row_height, self.column_width]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
    }
}

/// The key names are compared by: case-insensitive and trimmed.
pub fn style_key(name: &str) -> String {
    name.trim().to_uppercase()
}

impl Document {
    /// The table styles, `Standard` first.
    pub fn table_styles(&self) -> &[TableStyle] {
        &self.table_styles
    }

    pub fn table_style(&self, name: &str) -> Option<&TableStyle> {
        let key = style_key(name);
        self.table_styles.iter().find(|s| style_key(&s.name) == key)
    }

    /// The style new tables are made in.
    pub fn current_table_style(&self) -> &TableStyle {
        self.table_style(&self.current_table_style)
            .or_else(|| self.table_styles.first())
            .unwrap_or(&STANDARD_FALLBACK)
    }

    /// How many tables are in the style called `name`.
    pub fn table_style_users(&self, name: &str) -> usize {
        let key = style_key(name);
        self.objects()
            .iter()
            .filter(|o| matches!(&o.entity, Entity::Table(t) if style_key(&t.style) == key))
            .count()
    }

    /// Every table in the style called `old`, as it is in `style`: the
    /// changes that follow a style being modified or renamed. Tables that
    /// already look so are left out.
    pub fn restyled_tables(&self, old: &str, style: &TableStyle) -> Vec<(EntityId, Entity)> {
        let key = style_key(old);
        self.objects()
            .iter()
            .filter_map(|o| match &o.entity {
                Entity::Table(t) if style_key(&t.style) == key => {
                    let next = style.applied_to(t);
                    (next != **t).then(|| (o.id, Entity::Table(Box::new(next))))
                }
                _ => None,
            })
            .collect()
    }

    /// Replace the styles and the current one. Styles with no name, a name
    /// already taken or sizes that cannot be drawn with are dropped, and
    /// `Standard` is put back if it is missing. Returns what was there.
    pub fn set_table_styles(
        &mut self,
        mut styles: Vec<TableStyle>,
        current: &str,
    ) -> (Vec<TableStyle>, String) {
        let mut seen = std::collections::HashSet::new();
        styles.retain_mut(|s| {
            s.name = s.name.trim().to_owned();
            !s.name.is_empty() && s.is_valid() && seen.insert(style_key(&s.name))
        });
        if !seen.contains(&style_key(STANDARD)) {
            styles.insert(0, TableStyle::standard());
        }
        let current = styles
            .iter()
            .find(|s| style_key(&s.name) == style_key(current))
            .map_or_else(|| STANDARD.to_owned(), |s| s.name.clone());
        let old = std::mem::replace(&mut self.table_styles, styles);
        let old_current = std::mem::replace(&mut self.current_table_style, current);
        (old, old_current)
    }
}

static STANDARD_FALLBACK: std::sync::LazyLock<TableStyle> =
    std::sync::LazyLock::new(TableStyle::standard);

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> TableStyle {
        TableStyle {
            name: name.into(),
            ..TableStyle::standard()
        }
    }

    #[test]
    fn restyling_gives_a_table_the_styles_text_and_leaves_its_sizes() {
        let mut doc = Document::default();
        let table = Table::new(
            crate::Point::new(0.0, 0.0),
            2,
            2,
            9.0,
            20.0,
            2.5,
            TextStyleId::STANDARD,
        );
        let id = doc.add(Entity::Table(Box::new(table)));
        assert_eq!(doc.table_style_users("standard"), 1);
        let style = TableStyle {
            name: "Parts".into(),
            text_height: 4.0,
            ..TableStyle::standard()
        };
        let changes = doc.restyled_tables("Standard", &style);
        let [(changed, Entity::Table(next))] = changes.as_slice() else {
            panic!("one table");
        };
        assert_eq!(*changed, id);
        assert_eq!((next.style.as_str(), next.text_height), ("Parts", 4.0));
        assert_eq!(next.rows, [9.0, 9.0]);
        assert!(doc.restyled_tables("Parts", &style).is_empty());
    }

    #[test]
    fn a_new_drawing_has_the_standard_style_current() {
        let doc = Document::default();
        assert_eq!(doc.table_styles().len(), 1);
        assert_eq!(doc.current_table_style().name, STANDARD);
    }

    #[test]
    fn setting_keeps_standard_drops_bad_ones_and_finds_the_current() {
        let mut doc = Document::default();
        let mut zero = named("Zero");
        zero.row_height = 0.0;
        let styles = vec![
            named("Parts"),
            named(" parts "),
            named(""),
            zero,
            named("Notes"),
        ];
        let (old, old_current) = doc.set_table_styles(styles, "notes");
        assert_eq!((old.len(), old_current.as_str()), (1, STANDARD));
        let names: Vec<_> = doc.table_styles().iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Standard", "Parts", "Notes"]);
        assert_eq!(doc.current_table_style().name, "Notes");
        // A current style that is gone falls back to Standard.
        doc.set_table_styles(vec![named("Parts")], "Notes");
        assert_eq!(doc.current_table_style().name, STANDARD);
    }
}
