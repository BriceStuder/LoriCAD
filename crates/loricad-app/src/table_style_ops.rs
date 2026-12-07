//! What the Table Style Manager does to the drawing's table styles: each is
//! one undo step and says what happened in the command line.

use loricad_commands::SetTableStyles;
use loricad_core::{table_style_key, TableStyle};
use rust_i18n::t;

use crate::state::AppState;

/// Why a table style could not be saved so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StyleError {
    Empty,
    /// A style of that name exists already.
    Taken(String),
    /// A size that is not above zero.
    Size,
    /// `Standard` cannot be renamed or deleted.
    Standard,
}

impl StyleError {
    /// What to tell the user.
    pub fn text(&self) -> String {
        match self {
            StyleError::Empty => t!("A table style needs a name.").into_owned(),
            StyleError::Taken(name) => t!(
                "A table style named \"%{name}\" already exists.",
                name = name
            )
            .into_owned(),
            StyleError::Size => {
                t!("Text height, row height and column width must be above zero.").into_owned()
            }
            StyleError::Standard => {
                t!("The Standard table style cannot be renamed or deleted.").into_owned()
            }
        }
    }
}

impl AppState {
    fn table_styles_now(&self) -> (Vec<TableStyle>, String) {
        let doc = self.session().document();
        (
            doc.table_styles().to_vec(),
            doc.current_table_style().name.clone(),
        )
    }

    fn say_done(&mut self, text: String) {
        self.message = text.clone();
        self.cmdline.say(text);
    }

    /// Add a style.
    pub fn table_style_new(&mut self, mut style: TableStyle) -> Result<(), StyleError> {
        style.name = style.name.trim().to_owned();
        if style.name.is_empty() {
            return Err(StyleError::Empty);
        }
        if !style.is_valid() {
            return Err(StyleError::Size);
        }
        if self.session().document().table_style(&style.name).is_some() {
            return Err(StyleError::Taken(style.name));
        }
        let name = style.name.clone();
        let (mut all, current) = self.table_styles_now();
        all.push(style);
        self.perform(SetTableStyles::new("New table style", all, current));
        self.say_done(t!("Table style \"%{name}\" has been made.", name = name).into_owned());
        Ok(())
    }

    /// Change the style `old` to `style` (its name too, except Standard's).
    pub fn table_style_modify(
        &mut self,
        old: &str,
        mut style: TableStyle,
    ) -> Result<(), StyleError> {
        style.name = style.name.trim().to_owned();
        if style.name.is_empty() {
            return Err(StyleError::Empty);
        }
        if !style.is_valid() {
            return Err(StyleError::Size);
        }
        let (mut all, mut current) = self.table_styles_now();
        let Some(slot) = all
            .iter()
            .position(|s| table_style_key(&s.name) == table_style_key(old))
        else {
            return Ok(());
        };
        let renamed = table_style_key(&style.name) != table_style_key(old);
        if renamed && slot == 0 {
            return Err(StyleError::Standard);
        }
        if renamed
            && all
                .iter()
                .any(|s| table_style_key(&s.name) == table_style_key(&style.name))
        {
            return Err(StyleError::Taken(style.name));
        }
        if table_style_key(&current) == table_style_key(old) {
            current = style.name.clone();
        }
        let name = style.name.clone();
        all[slot] = style;
        self.perform(SetTableStyles::new("Modify table style", all, current));
        self.say_done(t!("Table style \"%{name}\" has been changed.", name = name).into_owned());
        Ok(())
    }

    /// Make `name` the style new tables use.
    pub fn table_style_set_current(&mut self, name: &str) {
        let (all, current) = self.table_styles_now();
        if table_style_key(&current) == table_style_key(name) {
            return;
        }
        self.perform(SetTableStyles::new(
            "Set current table style",
            all,
            name.to_owned(),
        ));
        self.say_done(t!("Table style \"%{name}\" is now current.", name = name).into_owned());
    }

    /// Delete a style; Standard stays. Tables already made in it are kept as
    /// they are.
    pub fn table_style_delete(&mut self, name: &str) -> Result<(), StyleError> {
        let (mut all, current) = self.table_styles_now();
        if all
            .first()
            .is_none_or(|s| table_style_key(&s.name) == table_style_key(name))
        {
            return Err(StyleError::Standard);
        }
        all.retain(|s| table_style_key(&s.name) != table_style_key(name));
        self.perform(SetTableStyles::new("Delete table style", all, current));
        self.say_done(t!("Table style \"%{name}\" has been deleted.", name = name).into_owned());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(name: &str, text_height: f64) -> TableStyle {
        TableStyle {
            name: name.into(),
            text_height,
            ..TableStyle::standard()
        }
    }

    #[test]
    fn a_style_is_made_changed_made_current_and_deleted_each_undoable() {
        let mut state = AppState::new();
        assert_eq!(state.table_style_new(style("Parts", 3.5)), Ok(()));
        assert_eq!(state.session().document().table_styles().len(), 2);
        assert_eq!(
            state.table_style_new(style("parts", 3.5)),
            Err(StyleError::Taken("parts".into()))
        );
        state.table_style_set_current("Parts");
        assert_eq!(
            state.session().document().current_table_style().name,
            "Parts"
        );
        assert_eq!(
            state.table_style_modify("Parts", style("Notes", 4.0)),
            Ok(())
        );
        assert_eq!(
            state.session().document().current_table_style().name,
            "Notes"
        );
        assert_eq!(state.table_style_delete("Notes"), Ok(()));
        assert_eq!(
            state.session().document().current_table_style().name,
            "Standard"
        );
        state.undo();
        assert_eq!(state.session().document().table_styles().len(), 2);
    }

    #[test]
    fn standard_stays_and_bad_sizes_are_refused() {
        let mut state = AppState::new();
        assert_eq!(
            state.table_style_delete("Standard"),
            Err(StyleError::Standard)
        );
        assert_eq!(
            state.table_style_modify("Standard", style("Other", 2.5)),
            Err(StyleError::Standard)
        );
        assert_eq!(
            state.table_style_new(style("Zero", 0.0)),
            Err(StyleError::Size)
        );
        assert_eq!(
            state.table_style_new(style(" ", 2.5)),
            Err(StyleError::Empty)
        );
        // Standard's sizes can change under its own name.
        assert_eq!(
            state.table_style_modify("Standard", style("Standard", 3.0)),
            Ok(())
        );
        assert_eq!(
            state.session().document().current_table_style().text_height,
            3.0
        );
    }
}
