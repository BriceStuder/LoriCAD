//! What a plugin command reads and keeps of its own data beyond one object:
//! finding the objects that carry it, and the one entry it keeps on the
//! drawing (a line-number counter, a table of specifications). Like the rest
//! of `plugin_ops`, these are answered by the plugin's own connection while a
//! command of the plugin runs.

use std::collections::BTreeMap;

use loricad_core::{is_ext_type, EntityKind, EXT_REFS_MAX, EXT_REF_LISTS_MAX, EXT_TYPE_MAX};
use serde::Deserialize;

use crate::error::{ApiError, ErrorCode};
use crate::write::Target;

/// The objects an entry refers to, in lists the plugin names: each an object
/// of the drawing, or (`client_ref`) one the running command added.
pub type RefLists = BTreeMap<String, Vec<Target>>;

/// The objects carrying this plugin's data, a page at a time.
pub const FIND: &str = "plugin.find";
/// What the plugin keeps on the drawing, and keeping it.
pub const DRAWING_GET: &str = "plugin.drawing_get";
pub const DRAWING_SET: &str = "plugin.drawing_set";

/// Most objects in one page of `plugin.find`, and the most data in it: a page
/// ends at whichever comes first (but always holds one object), well inside
/// the 8 MiB frame.
pub const FIND_PAGE_MAX: usize = 1_000;
pub const FIND_PAGE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindArgs {
    pub call_id: u64,
    /// Only the objects the plugin gave this type.
    #[serde(default, rename = "type")]
    pub object_type: Option<String>,
    /// Only the objects edited without the plugin reviewing the edit.
    #[serde(default)]
    pub unreviewed: bool,
    /// Where the page starts: the `next` of the page before.
    #[serde(default)]
    pub offset: usize,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingGetArgs {
    pub call_id: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingSetArgs {
    pub call_id: u64,
    /// Any JSON, kept as text up to `loricad_core::EXT_VALUE_MAX`; `null`
    /// removes it.
    #[serde(default)]
    pub value: Option<serde_json::Value>,
}

/// A type a plugin names: a plain word (see `loricad_core::is_ext_type`).
pub fn check_type(name: Option<&str>) -> Result<(), ApiError> {
    match name {
        Some(name) if !is_ext_type(name) => Err(ApiError::new(
            ErrorCode::InvalidArguments,
            format!("A type is 1 to {EXT_TYPE_MAX} letters, digits, '_' or '-'; {name:?} is not."),
        )),
        _ => Ok(()),
    }
}

/// The names and the number of the references a plugin gives an object.
pub fn check_refs(refs: &RefLists) -> Result<(), ApiError> {
    if let Some(name) = refs.keys().find(|name| !is_ext_type(name)) {
        return Err(ApiError::new(
            ErrorCode::InvalidArguments,
            format!(
                "The name of a list of references is 1 to {EXT_TYPE_MAX} letters, digits, '_' or '-'; {name:?} is not."
            ),
        ));
    }
    let count: usize = refs.values().map(Vec::len).sum();
    if refs.len() > EXT_REF_LISTS_MAX || count > EXT_REFS_MAX {
        return Err(ApiError::new(
            ErrorCode::PayloadTooLarge,
            format!(
                "An object may refer to at most {EXT_REFS_MAX} objects, in {EXT_REF_LISTS_MAX} lists."
            ),
        ));
    }
    Ok(())
}

/// The kinds an object prompt takes, by their wire names (`"line"`,
/// `"polyline"`, `"block_reference"`...); empty takes any.
pub fn kinds_of(names: &[String]) -> Result<Vec<EntityKind>, ApiError> {
    names
        .iter()
        .map(|name| {
            EntityKind::from_wire(name).ok_or_else(|| {
                ApiError::new(
                    ErrorCode::InvalidArguments,
                    format!("{name:?} is not a kind of object."),
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_wire_names_and_types_plain_words() {
        let kinds = kinds_of(&["line".into(), "Polyline".into()]).unwrap();
        assert_eq!(kinds, vec![EntityKind::Line, EntityKind::Polyline]);
        assert!(kinds_of(&["pipe".into()]).is_err());
        assert!(check_type(Some("valve")).is_ok());
        assert!(check_type(None).is_ok());
        assert!(check_type(Some("pid:valve")).is_err());
    }

    #[test]
    fn references_have_plain_names_and_a_limit() {
        let refs = |name: &str, n: usize| -> RefLists {
            let target = Target::Ref {
                client_ref: "a".into(),
            };
            [(name.to_owned(), vec![target; n])].into()
        };
        assert!(check_refs(&refs("arrows", EXT_REFS_MAX)).is_ok());
        assert!(check_refs(&refs("my arrows", 1)).is_err());
        let many = check_refs(&refs("arrows", EXT_REFS_MAX + 1)).unwrap_err();
        assert_eq!(many.code, ErrorCode::PayloadTooLarge);
    }

    #[test]
    fn find_reads_its_type_under_the_wire_name() {
        let args: FindArgs =
            serde_json::from_value(serde_json::json!({"call_id": 1, "type": "line"})).unwrap();
        assert_eq!(args.object_type.as_deref(), Some("line"));
        assert_eq!(args.offset, 0);
        assert!(!args.unreviewed);
    }
}
