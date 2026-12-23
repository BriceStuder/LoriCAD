//! A block reference from the wire (`NewGeometry::Insert`): the block by
//! name, placed, with its attribute values by tag. Built with the core's own
//! insert (`Insert::new`, `BlockDef::new_references`), as INSERT builds one.

use std::collections::BTreeMap;
use std::sync::Arc;

use loricad_core::block::{typed_value, FieldText};
use loricad_core::{BlockDef, Document, Entity, Insert, Point};

use crate::convert::is_writable;
use crate::entity::PointDto;
use crate::limits::STRING_BYTES_MAX;
use crate::write::GeometryPatch;
use crate::{ApiError, ErrorCode};

/// Most attribute values one insert may be given.
pub const VALUES_MAX: usize = 1_000;

fn refuse(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::InvalidArguments, message)
}

/// `NewGeometry::Insert` in `doc` (any other geometry is not this one), at
/// the scale given: the app, which knows the space it goes in, multiplies it
/// by the ratio of the block's units to that space's.
pub fn from_new(doc: &Document, geometry: &crate::write::NewGeometry) -> Result<Entity, ApiError> {
    let crate::write::NewGeometry::Insert {
        block,
        insertion,
        scale,
        rotation,
        values,
    } = geometry
    else {
        return Err(refuse("This is not a block reference."));
    };
    insert_of(
        block_to_insert(doc, block)?,
        insertion,
        *scale,
        *rotation,
        values,
    )
}

/// The block `name` names in `doc`: one that can be inserted (not an
/// external reference, not an anonymous block such as a dimension's).
pub fn block_to_insert<'a>(doc: &'a Document, name: &str) -> Result<&'a Arc<BlockDef>, ApiError> {
    let block = doc.block_named(name).ok_or_else(|| {
        ApiError::new(
            ErrorCode::EntityNotFound,
            format!("The drawing has no block named {name:?}."),
        )
        .detail("block", name)
    })?;
    if block.name.starts_with('*') || doc.is_xref_block(block.id) {
        return Err(refuse(format!(
            "{name:?} is not a block that can be inserted."
        )));
    }
    Ok(block)
}

/// An insert of `block`, checked: a usable point, a scale that is a number
/// other than 0, and values only for the block's own attributes that are
/// not constant.
pub fn insert_of(
    block: &Arc<BlockDef>,
    insertion: &PointDto,
    scale: f64,
    rotation: f64,
    values: &BTreeMap<String, String>,
) -> Result<Entity, ApiError> {
    let at = Point::new(insertion.x, insertion.y);
    if !at.x.is_finite() || !at.y.is_finite() {
        return Err(refuse("The insertion point is not a usable point."));
    }
    if !scale.is_finite() || scale == 0.0 {
        return Err(refuse("The scale must be a number other than 0."));
    }
    if !rotation.is_finite() {
        return Err(refuse("The rotation must be a number."));
    }
    check_sizes(values)?;
    let definitions: Vec<_> = block.attribute_definitions().map(|(_, d)| d).collect();
    for tag in values.keys() {
        match definitions.iter().find(|d| d.tag.eq_ignore_ascii_case(tag)) {
            None => {
                return Err(
                    refuse(format!("Block {:?} has no attribute {tag:?}.", block.name))
                        .detail("tag", tag.as_str()),
                )
            }
            Some(d) if d.flags.constant() => {
                return Err(refuse(format!(
                    "Attribute {tag:?} of block {:?} is constant: it cannot be given a value.",
                    block.name
                )))
            }
            Some(_) => {}
        }
    }
    let mut insert = Insert::new(Arc::clone(block), at);
    insert.scale_x = scale;
    insert.scale_y = scale;
    insert.rotation = rotation;
    insert.attributes = block.new_references(|d| {
        values
            .iter()
            .find(|(tag, _)| d.tag.eq_ignore_ascii_case(tag))
            .map_or_else(
                || d.default_value.clone(),
                |(_, v)| FieldText::from(v.as_str()),
            )
    });
    Ok(Entity::Insert(Box::new(insert)))
}

/// Whether the API can change some fields of its shape: what it can build,
/// and a block reference, which it cannot replace.
pub fn is_patchable(entity: &Entity) -> bool {
    is_writable(entity) || matches!(entity, Entity::Insert(_))
}

/// Attribute values by tag.
type Values = BTreeMap<String, String>;

/// Not too many values, nor one too long.
fn check_sizes(values: &Values) -> Result<(), ApiError> {
    if values.len() > VALUES_MAX {
        return Err(refuse(format!(
            "An insert may be given at most {VALUES_MAX} attribute values."
        )));
    }
    match values.iter().find(|(_, v)| v.len() > STRING_BYTES_MAX) {
        Some((tag, _)) => Err(ApiError::new(
            ErrorCode::PayloadTooLarge,
            format!("The value of {tag} is longer than {STRING_BYTES_MAX} bytes."),
        )),
        None => Ok(()),
    }
}

/// `old` moved, turned or with other attribute values (`GeometryPatch::Insert`).
/// A tag names one attribute the insert has; one holding a data field is not
/// written over, as in the Properties panel.
pub fn patched(old: &Insert, patch: &GeometryPatch) -> Result<Entity, ApiError> {
    let GeometryPatch::Insert {
        insertion,
        rotation,
        values,
    } = patch
    else {
        return Err(refuse("Only an \"insert\" patch fits a block reference."));
    };
    check_sizes(values)?;
    let mut insert = old.clone();
    if let Some(at) = insertion {
        if !at.x.is_finite() || !at.y.is_finite() {
            return Err(refuse("The insertion point is not a usable point."));
        }
        insert.insertion = Point::new(at.x, at.y);
    }
    if let Some(rotation) = *rotation {
        if !rotation.is_finite() {
            return Err(refuse("The rotation must be a number."));
        }
        insert.rotation = rotation;
    }
    for (tag, value) in values {
        let wrong = |why: &str| {
            let block = &old.block.name;
            refuse(format!("Block {block:?} {why} attribute {tag:?}.")).detail("tag", tag)
        };
        let mut named = (insert.attributes.iter_mut()).filter(|a| a.tag.eq_ignore_ascii_case(tag));
        let attribute = named.next().ok_or_else(|| wrong("has no"))?;
        if named.next().is_some() {
            return Err(wrong("has more than one"));
        }
        if attribute.value.has_fields() {
            return Err(wrong("has a data field in"));
        }
        attribute.value = typed_value(value, attribute.text.lines.is_some());
    }
    Ok(Entity::Insert(Box::new(insert)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::block::{AttributeDefinition, AttributeDefinitionId, AttributeFlags};
    use loricad_core::block::{AttributeText, BlockEntity};
    use loricad_core::{Attributes, BlockId, BlockObjectId, LayerId, TextStyleId};

    fn definition(id: u64, tag: &str, flags: u16) -> BlockEntity {
        let d = AttributeDefinition {
            id: AttributeDefinitionId(id),
            tag: tag.into(),
            prompt: String::new(),
            default_value: FieldText::from("-"),
            flags: AttributeFlags(flags),
            lock_position: false,
            field_length: 0,
            numbered: false,
            text: AttributeText::new(Point::default(), 2.0, TextStyleId::STANDARD),
        };
        BlockEntity::new(
            BlockObjectId(id),
            Entity::AttributeDefinition(Box::new(d)),
            Attributes::on_layer(LayerId::DEFAULT),
        )
    }

    fn valve() -> Arc<BlockDef> {
        Arc::new(BlockDef {
            unit: Default::default(),
            id: BlockId(1),
            name: "VALVE".into(),
            base: Point::default(),
            description: String::new(),
            entities: vec![
                definition(1, "TAG", 0),
                definition(2, "SIZE", 0),
                definition(3, "MAKER", AttributeFlags::CONSTANT),
            ],
            dynamic: None,
        })
    }

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(t, v)| ((*t).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn values_go_by_tag_and_the_rest_keep_their_defaults() {
        let at = PointDto { x: 5.0, y: 1.0 };
        let entity = insert_of(&valve(), &at, 2.0, 0.5, &values(&[("size", "DN50")])).unwrap();
        let Entity::Insert(insert) = entity else {
            panic!("an insert")
        };
        assert_eq!(
            (insert.scale_x, insert.scale_y, insert.rotation),
            (2.0, 2.0, 0.5)
        );
        let got: Vec<_> = insert
            .attributes
            .iter()
            .map(|a| (a.tag.clone(), a.value.display()))
            .collect();
        assert_eq!(
            got,
            [("TAG".into(), "-".into()), ("SIZE".into(), "DN50".into())]
        );
    }

    #[test]
    fn a_patch_changes_only_what_it_names() {
        let patch = |rotation, pairs| GeometryPatch::Insert {
            insertion: None,
            rotation,
            values: values(pairs),
        };
        let at = PointDto { x: 5.0, y: 1.0 };
        let Entity::Insert(old) =
            insert_of(&valve(), &at, 2.0, 0.5, &values(&[("TAG", "V-1")])).unwrap()
        else {
            panic!("an insert")
        };
        let Entity::Insert(new) = patched(&old, &patch(Some(0.0), &[("size", "DN80")])).unwrap()
        else {
            panic!("an insert")
        };
        assert_eq!((new.insertion, new.scale_x), (old.insertion, 2.0));
        assert_eq!(new.rotation, 0.0);
        let got: Vec<_> = new.attributes.iter().map(|a| a.value.display()).collect();
        assert_eq!(got, ["V-1", "DN80"]);
        assert!(patched(&old, &patch(None, &[("COLOUR", "red")])).is_err());
        assert!(patched(&old, &patch(Some(f64::NAN), &[])).is_err());
    }

    #[test]
    fn an_unknown_or_constant_tag_and_a_zero_scale_are_refused() {
        let at = PointDto { x: 0.0, y: 0.0 };
        assert!(insert_of(&valve(), &at, 1.0, 0.0, &values(&[("COLOUR", "red")])).is_err());
        assert!(insert_of(&valve(), &at, 1.0, 0.0, &values(&[("MAKER", "x")])).is_err());
        assert!(insert_of(&valve(), &at, 0.0, 0.0, &values(&[])).is_err());
    }
}
