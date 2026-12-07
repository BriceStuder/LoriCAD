//! Table styles (TABLESTYLE): what a new table starts with: its text style
//! and height and the size of its rows and columns. They belong to the
//! drawing. A table keeps what it was made with; changing a style does not
//! restyle tables already drawn.

use crate::{Document, TextStyleId};

/// The name of the style every drawing has and that cannot be removed.
pub const STANDARD: &str = "Standard";

#[derive(Clone, Debug, PartialEq)]
pub struct TableStyle {
    pub name: String,
    pub text_style: TextStyleId,
    pub text_height: f64,
    pub row_height: f64,
    pub column_width: f64,
}

impl TableStyle {
    pub fn standard() -> Self {
        Self {
            name: STANDARD.to_owned(),
            text_style: TextStyleId::STANDARD,
            text_height: 2.5,
            row_height: 8.0,
            column_width: 30.0,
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
