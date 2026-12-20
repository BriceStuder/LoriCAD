//! The native file's external-reference records.
//!
//! The root block is written in the drawing's ordinary `blocks` list, empty;
//! this record keeps the reference's identity (path, kind, unloaded state,
//! clip and bound layers). What the referenced drawing holds stays in its own
//! file and is read from there when the drawing opens, so a drawing never
//! carries a second copy that can go out of date. A file an earlier build
//! wrote with that copy in it is read without it.

use std::borrow::Cow;

use loricad_core::{BlockDef, Document, XrefDef, XrefKind, XrefLayer, XrefPathType, XrefReport};
use serde::{Deserialize, Serialize};

use super::block::Blocks;
use super::limits;
use crate::FileError;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum PathTypeDto {
    Full,
    #[default]
    Relative,
    #[serde(rename = "none")]
    NoPath,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum KindDto {
    #[default]
    Attach,
    Overlay,
}

#[derive(Serialize, Deserialize)]
pub(super) struct XrefDto {
    /// The root block's id in `blocks`.
    block: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    path: String,
    #[serde(default)]
    path_type: PathTypeDto,
    #[serde(default)]
    kind: KindDto,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unloaded: bool,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "limits::table_rows"
    )]
    layers: Vec<BoundLayerDto>,
    /// The `XCLIP` boundary, when the reference has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clip: Option<ClipDto>,
}

#[derive(Serialize, Deserialize)]
struct ClipDto {
    #[serde(deserialize_with = "limits::table_rows")]
    points: Vec<[f64; 2]>,
    #[serde(default = "yes")]
    enabled: bool,
}

#[derive(Serialize, Deserialize)]
struct BoundLayerDto {
    source: String,
    layer: u64,
}

impl PathTypeDto {
    fn of(kind: XrefPathType) -> Self {
        match kind {
            XrefPathType::Full => Self::Full,
            XrefPathType::Relative => Self::Relative,
            XrefPathType::NoPath => Self::NoPath,
        }
    }

    fn into_core(self) -> XrefPathType {
        match self {
            Self::Full => XrefPathType::Full,
            Self::Relative => XrefPathType::Relative,
            Self::NoPath => XrefPathType::NoPath,
        }
    }
}

impl KindDto {
    fn of(kind: XrefKind) -> Self {
        match kind {
            XrefKind::Attach => Self::Attach,
            XrefKind::Overlay => Self::Overlay,
        }
    }

    fn into_core(self) -> XrefKind {
        match self {
            Self::Attach => XrefKind::Attach,
            Self::Overlay => XrefKind::Overlay,
        }
    }
}

impl XrefDto {
    /// The file's record for `xref`.
    pub(super) fn of(xref: &XrefDef) -> Self {
        Self {
            block: xref.block.0,
            path: xref.path.clone(),
            path_type: PathTypeDto::of(xref.path_type),
            kind: KindDto::of(xref.kind),
            unloaded: xref.unloaded,
            layers: xref
                .layers
                .iter()
                .map(|l| BoundLayerDto {
                    source: l.source.clone(),
                    layer: l.layer.0,
                })
                .collect(),
            clip: xref.clip.as_ref().map(|clip| ClipDto {
                points: clip.boundary.iter().map(|p| [p.x, p.y]).collect(),
                enabled: clip.enabled,
            }),
        }
    }

    /// The root block's id.
    pub(super) fn root(&self) -> u64 {
        self.block
    }

    /// This record as the drawing's, still to be read from its source.
    pub(super) fn into_record(self, roots: &Blocks) -> Result<XrefDef, FileError> {
        if !roots.contains_key(&self.block) {
            return Err(FileError::Invalid(format!(
                "an external reference points at block {}, which is not in the drawing",
                self.block
            )));
        }
        Ok(XrefDef {
            block: loricad_core::BlockId(self.block),
            path: self.path,
            path_type: self.path_type.into_core(),
            kind: self.kind.into_core(),
            unloaded: self.unloaded,
            stamp: None,
            layers: self
                .layers
                .into_iter()
                .map(|l| XrefLayer {
                    source: l.source,
                    layer: loricad_core::LayerId(l.layer),
                })
                .collect(),
            blocks: Vec::new(),
            clip: self.clip.map(|clip| loricad_core::XrefClip {
                boundary: clip
                    .points
                    .into_iter()
                    .map(|[x, y]| loricad_core::Point::new(x, y))
                    .collect(),
                enabled: clip.enabled,
            }),
            report: XrefReport::default(),
        })
    }
}

/// Whether a point is the origin, for leaving `INSBASE` out.
pub(super) fn is_origin(p: &[f64; 2]) -> bool {
    p[0] == 0.0 && p[1] == 0.0
}

/// Whether `VISRETAIN` is true, for leaving it out.
pub(super) fn is_true(value: &bool) -> bool {
    *value
}

/// `VISRETAIN`'s value when a file does not say.
pub(super) fn yes() -> bool {
    true
}

/// `XCLIPFRAME`'s initial value, for leaving it out.
pub(super) fn two() -> u8 {
    2
}

/// Whether `XCLIPFRAME` is the initial value, for leaving it out.
pub(super) fn is_two(value: &u8) -> bool {
    *value == 2
}

/// `block` as the block table writes it: a reference's root without what was
/// read from its source.
pub(super) fn written<'a>(document: &Document, block: &'a BlockDef) -> Cow<'a, BlockDef> {
    if document.xref(block.id).is_none() {
        return Cow::Borrowed(block);
    }
    Cow::Owned(BlockDef {
        id: block.id,
        name: block.name.clone(),
        base: block.base,
        description: block.description.clone(),
        unit: block.unit,
        entities: Vec::new(),
        dynamic: None,
    })
}
