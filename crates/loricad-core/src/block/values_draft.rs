//! What the attribute values form holds while a block is inserted (`ATTDIA`
//! 1): one row per attribute definition of the block, in definition order,
//! each with the value typed so far (text and data fields, a field kept as
//! one unit: see [`super::field_edit`]). The form is drawn by the app (the insert
//! dialog, later the Blocks palette); turning it into the insert's references
//! is here, so it is tested without a window.

use std::sync::Arc;

use super::attribute::{AttributeDefinitionId, AttributeReference};
use super::field_edit;
use super::{BlockDef, DataField, FieldRun, FieldText};

/// One attribute of the block being inserted.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueRow {
    pub definition: AttributeDefinitionId,
    pub tag: String,
    /// The definition's prompt; the tag when it has none.
    pub prompt: String,
    /// The value as it is being edited: text and data fields.
    pub runs: Vec<FieldRun>,
    /// The definition's default, kept as it is while the value is unchanged.
    pub default: FieldText,
    /// Where the caret was in the value, in characters as it reads, for a
    /// field to go in there; the end when it is not known.
    pub caret: Option<usize>,
    pub invisible: bool,
    /// Preset: not asked, so it is shown with the others, folded away.
    pub preset: bool,
    /// Constant: every insert draws the definition's value; shown, never
    /// edited.
    pub constant: bool,
}

impl ValueRow {
    /// The value this row gives the insert.
    pub fn value(&self) -> FieldText {
        if self.runs == field_edit::runs_of(&self.default) {
            self.default.clone()
        } else {
            field_edit::text_of(&self.runs)
        }
    }

    /// The value as it reads, each field by its value.
    pub fn text(&self) -> String {
        field_edit::shown(&self.runs)
    }

    /// Make the value the plain text `text`.
    pub fn set_text(&mut self, text: &str) {
        self.runs = field_edit::runs_of(&FieldText::Literal(text.to_owned()));
    }

    /// Whether the value holds a data field.
    pub fn has_field(&self) -> bool {
        self.runs.iter().any(|r| matches!(r, FieldRun::Field(_)))
    }

    /// Asked in the form's main list (not preset, not constant).
    pub fn asked(&self) -> bool {
        !self.preset && !self.constant
    }
}

/// The form for one insert of `block`, drawn at `scale` and `rotation` in
/// its preview, as it is placed.
#[derive(Clone, Debug, PartialEq)]
pub struct ValuesDraft {
    pub block: Arc<BlockDef>,
    pub scale: (f64, f64),
    /// Radians counter-clockwise.
    pub rotation: f64,
    pub rows: Vec<ValueRow>,
    /// The row to come back to when the form opens again (after the Field
    /// dialog); the first asked one otherwise.
    pub resume_at: Option<usize>,
}

impl ValuesDraft {
    /// Every attribute of `block`, each starting from its default.
    pub fn new(block: Arc<BlockDef>, scale: (f64, f64), rotation: f64) -> Self {
        let rows = block
            .attribute_definitions()
            .map(|(_, d)| ValueRow {
                definition: d.id,
                tag: d.tag.clone(),
                prompt: if d.prompt.is_empty() {
                    d.tag.clone()
                } else {
                    d.prompt.clone()
                },
                runs: field_edit::runs_of(&d.default_value),
                default: d.default_value.clone(),
                caret: None,
                invisible: d.flags.invisible(),
                preset: d.flags.preset(),
                constant: d.flags.constant(),
            })
            .collect();
        Self {
            block,
            scale,
            rotation,
            rows,
            resume_at: None,
        }
    }

    /// Put the data field `field` (evaluated, so it shows its value) in row
    /// `row` where its caret was, and come back to that row.
    pub fn set_field(&mut self, row: usize, field: DataField) {
        if let Some(r) = self.rows.get_mut(row).filter(|r| !r.constant) {
            let at = r.caret.unwrap_or_else(|| r.text().chars().count());
            r.runs = field_edit::with_field(&r.runs, at, field);
            r.caret = None;
            self.resume_at = Some(row);
        }
    }

    /// Whether there is anything to ask: a block whose attributes are all
    /// preset or constant opens no form.
    pub fn asks_anything(&self) -> bool {
        self.rows.iter().any(ValueRow::asked)
    }

    /// The insert's references: one per non-constant definition, in
    /// definition order, each with its row's value.
    pub fn references(&self) -> Vec<AttributeReference> {
        self.references_but(None)
    }

    /// As [`references`](Self::references), with the value of row `left_out`
    /// (if any) left empty, so a preview can draw that one apart.
    pub fn references_but(&self, left_out: Option<usize>) -> Vec<AttributeReference> {
        self.block
            .attribute_definitions()
            .filter(|(_, d)| !d.flags.constant())
            .map(|(_, d)| {
                let row = self.rows.iter().position(|r| r.definition == d.id);
                let value = match row {
                    Some(i) if Some(i) == left_out => FieldText::default(),
                    Some(i) => self.rows[i].value(),
                    None => d.default_value.clone(),
                };
                d.reference(value)
            })
            .collect()
    }

    /// The references every attribute's default gives (Cancel).
    pub fn defaults(&self) -> Vec<AttributeReference> {
        self.block
            .attribute_definitions()
            .filter(|(_, d)| !d.flags.constant())
            .map(|(_, d)| d.reference(d.default_value.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::attribute::{AttributeDefinition, AttributeFlags, AttributeText};
    use crate::block::BlockEntity;
    use crate::{Attributes, BlockId, BlockObjectId, Entity, LayerId, Point, TextStyleId};

    fn definition(id: u64, tag: &str, prompt: &str, default: &str, flags: u16) -> BlockEntity {
        let d = AttributeDefinition {
            id: AttributeDefinitionId(id),
            tag: tag.into(),
            prompt: prompt.into(),
            default_value: FieldText::from(default),
            flags: AttributeFlags(flags),
            lock_position: true,
            field_length: 0,
            text: AttributeText::new(Point::default(), 2.5, TextStyleId::STANDARD),
        };
        BlockEntity::new(
            BlockObjectId(id),
            Entity::AttributeDefinition(Box::new(d)),
            Attributes::on_layer(LayerId::DEFAULT),
        )
    }

    fn block() -> Arc<BlockDef> {
        Arc::new(BlockDef {
            unit: Default::default(),
            id: BlockId(1),
            name: "Tag".into(),
            base: Point::default(),
            description: String::new(),
            entities: vec![
                definition(1, "REF", "Reference", "A-01", 0),
                definition(2, "MAKER", "", "ACME", AttributeFlags::PRESET),
                definition(3, "KIND", "Kind", "Valve", AttributeFlags::CONSTANT),
                definition(4, "NOTE", "Note", "", AttributeFlags::INVISIBLE),
            ],
            dynamic: None,
        })
    }

    fn values(refs: &[AttributeReference]) -> Vec<(String, String)> {
        refs.iter()
            .map(|r| (r.tag.clone(), r.value.display()))
            .collect()
    }

    #[test]
    fn rows_start_from_the_defaults_and_say_what_each_attribute_is() {
        let draft = ValuesDraft::new(block(), (1.0, 1.0), 0.0);
        let rows: Vec<_> = draft
            .rows
            .iter()
            .map(|r| (r.prompt.clone(), r.text(), r.asked(), r.invisible))
            .collect();
        assert_eq!(
            rows,
            [
                ("Reference".into(), "A-01".into(), true, false),
                ("MAKER".into(), "ACME".into(), false, false),
                ("Kind".into(), "Valve".into(), false, false),
                ("Note".into(), String::new(), true, true),
            ]
        );
        assert!(draft.asks_anything());
    }

    #[test]
    fn typed_values_become_the_references_and_constants_have_none() {
        let mut draft = ValuesDraft::new(block(), (1.0, 1.0), 0.0);
        draft.rows[0].set_text("A-02");
        draft.rows[1].set_text("Other");
        assert_eq!(
            values(&draft.references()),
            [
                ("REF".into(), "A-02".into()),
                ("MAKER".into(), "Other".into()),
                ("NOTE".into(), String::new()),
            ]
        );
        assert_eq!(
            values(&draft.defaults())[..2],
            [
                ("REF".into(), "A-01".into()),
                ("MAKER".into(), "ACME".into())
            ]
        );
    }

    #[test]
    fn a_field_goes_in_where_the_caret_was_and_text_stays_around_it() {
        let mut draft = ValuesDraft::new(block(), (1.0, 1.0), 0.0);
        draft.rows[0].caret = Some(2);
        draft.set_field(0, DataField::variable("Title", ""));
        assert!(draft.rows[0].has_field());
        assert_eq!(draft.resume_at, Some(0));
        let FieldText::Runs(runs) = &draft.references()[0].value else {
            panic!("text and a field")
        };
        assert_eq!(runs.len(), 3, "A- then the field then 01");
        draft.rows[0].set_text("typed");
        assert!(!draft.rows[0].has_field());
        assert_eq!(draft.references()[0].value.display(), "typed");
        let before = draft.rows[2].clone();
        draft.set_field(2, DataField::variable("Title", ""));
        assert_eq!(draft.rows[2], before, "a constant takes no field");
    }

    #[test]
    fn a_row_left_out_for_the_preview_is_empty() {
        let draft = ValuesDraft::new(block(), (1.0, 1.0), 0.0);
        let refs = draft.references_but(Some(0));
        assert_eq!(refs[0].value.display(), "");
        assert_eq!(refs[1].value.display(), "ACME");
    }

    #[test]
    fn a_block_with_only_preset_and_constant_attributes_asks_nothing() {
        let mut b = (*block()).clone();
        b.entities.retain(|e| match &e.entity {
            Entity::AttributeDefinition(d) => d.flags.preset() || d.flags.constant(),
            _ => true,
        });
        assert!(!ValuesDraft::new(Arc::new(b), (1.0, 1.0), 0.0).asks_anything());
    }
}
