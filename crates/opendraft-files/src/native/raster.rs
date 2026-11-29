//! The native format's description of the image-definition table, the raster
//! display settings and the image entity.

use std::collections::HashSet;

use opendraft_core::{
    Document, ImageClip, ImageClipBoundary, ImageEntity, ImageFrameMode, ImageQuality, PixelOp,
    RasterImageDef, RasterImageDefId, RasterResolutionUnits, RasterSettings, RasterUnits,
};
use serde::{Deserialize, Serialize};

use super::entity::{from_point, point, PointDto};
use crate::FileError;

/// The image definitions and the display settings, flattened into the
/// drawing beside the other tables.
#[derive(Serialize, Deserialize)]
pub(super) struct TableDto {
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::limits::raster_defs"
    )]
    raster_defs: Vec<RasterDefDto>,
    #[serde(default)]
    next_raster_def_id: u64,
    /// Absent means the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    raster: Option<RasterSettingsDto>,
}

impl TableDto {
    pub(super) fn of(document: &Document) -> Self {
        TableDto {
            raster_defs: document
                .raster_defs()
                .iter()
                .map(RasterDefDto::from_def)
                .collect(),
            next_raster_def_id: document.next_raster_def_id(),
            raster: Some(RasterSettingsDto::from_settings(document.raster_settings())),
        }
    }

    pub(super) fn load(self, document: &mut Document) -> Result<(), FileError> {
        if let Some(raster) = self.raster {
            document.set_raster_settings(raster.to_settings()?);
        }
        let mut ids = HashSet::new();
        for def in self.raster_defs {
            if !ids.insert(def.id) {
                return Err(FileError::Invalid(format!(
                    "image definition {} appears twice",
                    def.id
                )));
            }
            document.push_raster_def(def.to_def());
        }
        document.reserve_raster_def_ids(self.next_raster_def_id.max(1));
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RasterDefDto {
    pub id: u64,
    pub name: String,
    pub path: String,
    pub size: [u32; 2],
    pub pixel_size: [f64; 2],
    #[serde(default = "loaded_default")]
    pub loaded: bool,
    pub units: u16,
}

fn loaded_default() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RasterSettingsDto {
    pub frame: u8,
    pub quality: u8,
    pub user_units: u8,
}

#[derive(Serialize, Deserialize)]
pub(super) struct ImageDto {
    pub def: u64,
    pub insertion: PointDto,
    pub u: PointDto,
    pub v: PointDto,
    pub size: [u32; 2],
    #[serde(default = "yes")]
    pub show: bool,
    #[serde(default)]
    pub show_when_not_aligned: bool,
    #[serde(default)]
    pub transparency: bool,
    #[serde(default = "fifty")]
    pub brightness: u8,
    #[serde(default = "fifty")]
    pub contrast: u8,
    #[serde(default)]
    pub fade: u8,
    #[serde(default)]
    pub clipping: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<ClipDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ops: Vec<OpDto>,
}

/// One clean-up step as it is saved.
#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum OpDto {
    Grey,
    Invert,
    Threshold {
        level: u8,
    },
    Despeckle {
        largest: u32,
    },
    Smooth,
    Erase {
        polygon: Vec<PointDto>,
        outside: bool,
    },
}

impl OpDto {
    fn from_op(op: &PixelOp) -> Self {
        match op {
            PixelOp::Grey => OpDto::Grey,
            PixelOp::Invert => OpDto::Invert,
            PixelOp::Threshold(level) => OpDto::Threshold { level: *level },
            PixelOp::Despeckle(largest) => OpDto::Despeckle { largest: *largest },
            PixelOp::Smooth => OpDto::Smooth,
            PixelOp::Erase { polygon, outside } => OpDto::Erase {
                polygon: polygon.iter().map(|p| point(*p)).collect(),
                outside: *outside,
            },
        }
    }

    fn to_op(&self) -> Result<PixelOp, FileError> {
        Ok(match self {
            OpDto::Grey => PixelOp::Grey,
            OpDto::Invert => PixelOp::Invert,
            OpDto::Threshold { level } => PixelOp::Threshold(*level),
            OpDto::Despeckle { largest } => PixelOp::Despeckle(*largest),
            OpDto::Smooth => PixelOp::Smooth,
            OpDto::Erase { polygon, outside } => PixelOp::Erase {
                polygon: polygon
                    .iter()
                    .map(|p| from_point(*p))
                    .collect::<Result<_, _>>()?,
                outside: *outside,
            },
        })
    }
}

fn yes() -> bool {
    true
}

fn fifty() -> u8 {
    50
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ClipDto {
    pub boundary: ClipBoundaryDto,
    #[serde(default)]
    pub inside: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub(super) enum ClipBoundaryDto {
    Rectangle {
        first: PointDto,
        second: PointDto,
    },
    Polygon {
        #[serde(deserialize_with = "super::limits::clip_vertices")]
        points: Vec<PointDto>,
    },
}

impl RasterDefDto {
    fn from_def(def: &RasterImageDef) -> Self {
        RasterDefDto {
            id: def.id.0,
            name: def.name.clone(),
            path: def.path.clone(),
            size: [def.size_px.0, def.size_px.1],
            pixel_size: [def.pixel_size.0, def.pixel_size.1],
            loaded: def.loaded,
            units: def.resolution_units.code(),
        }
    }

    fn to_def(&self) -> RasterImageDef {
        RasterImageDef {
            id: RasterImageDefId(self.id),
            name: self.name.clone(),
            path: self.path.clone(),
            size_px: (self.size[0], self.size[1]),
            pixel_size: (self.pixel_size[0], self.pixel_size[1]),
            loaded: self.loaded,
            resolution_units: RasterResolutionUnits::from_code(self.units),
        }
    }
}

impl RasterSettingsDto {
    fn from_settings(settings: RasterSettings) -> Self {
        RasterSettingsDto {
            frame: settings.frame.code(),
            quality: settings.quality as u8,
            user_units: settings.user_units.code(),
        }
    }

    fn to_settings(&self) -> Result<RasterSettings, FileError> {
        let frame = ImageFrameMode::from_code(self.frame).ok_or_else(|| {
            FileError::Invalid(format!(
                "an image frame mode of {} does not exist",
                self.frame
            ))
        })?;
        let quality = match self.quality {
            0 => ImageQuality::Draft,
            1 => ImageQuality::High,
            other => {
                return Err(FileError::Invalid(format!(
                    "an image quality of {other} does not exist"
                )))
            }
        };
        let user_units = RasterUnits::from_code(self.user_units).ok_or_else(|| {
            FileError::Invalid(format!(
                "an image insertion unit of {} does not exist",
                self.user_units
            ))
        })?;
        Ok(RasterSettings {
            frame,
            quality,
            user_units,
        })
    }
}

impl ImageDto {
    pub(super) fn from_image(image: &ImageEntity) -> Self {
        ImageDto {
            def: image.def.0,
            insertion: point(image.insertion),
            u: point(image.u),
            v: point(image.v),
            size: [image.size_px.0, image.size_px.1],
            show: image.show,
            show_when_not_aligned: image.show_when_not_aligned,
            transparency: image.transparency,
            brightness: image.brightness,
            contrast: image.contrast,
            fade: image.fade,
            clipping: image.clipping,
            clip: image.clip.as_ref().map(ClipDto::from_clip),
            ops: image.ops.iter().map(OpDto::from_op).collect(),
        }
    }

    pub(super) fn to_image(&self) -> Result<ImageEntity, FileError> {
        let entity = ImageEntity {
            def: RasterImageDefId(self.def),
            insertion: from_point(self.insertion)?,
            u: from_point(self.u)?,
            v: from_point(self.v)?,
            size_px: (self.size[0], self.size[1]),
            show: self.show,
            show_when_not_aligned: self.show_when_not_aligned,
            transparency: self.transparency,
            brightness: self.brightness,
            contrast: self.contrast,
            fade: self.fade,
            clipping: self.clipping,
            clip: self.clip.as_ref().map(ClipDto::to_clip).transpose()?,
            ops: self
                .ops
                .iter()
                .map(OpDto::to_op)
                .collect::<Result<_, _>>()?,
        };
        entity
            .validate()
            .map_err(|why| FileError::Invalid(format!("an image is not valid: {why}")))?;
        Ok(entity)
    }
}

impl ClipDto {
    fn from_clip(clip: &ImageClip) -> Self {
        ClipDto {
            boundary: ClipBoundaryDto::from_boundary(&clip.boundary),
            inside: clip.inside,
        }
    }

    fn to_clip(&self) -> Result<ImageClip, FileError> {
        Ok(ImageClip {
            boundary: self.boundary.to_boundary()?,
            inside: self.inside,
        })
    }
}

impl ClipBoundaryDto {
    fn from_boundary(boundary: &ImageClipBoundary) -> Self {
        match boundary {
            ImageClipBoundary::Rectangle { first, second } => ClipBoundaryDto::Rectangle {
                first: point(*first),
                second: point(*second),
            },
            ImageClipBoundary::Polygon(points) => ClipBoundaryDto::Polygon {
                points: points.iter().map(|p| point(*p)).collect(),
            },
        }
    }

    fn to_boundary(&self) -> Result<ImageClipBoundary, FileError> {
        Ok(match self {
            ClipBoundaryDto::Rectangle { first, second } => ImageClipBoundary::Rectangle {
                first: from_point(*first)?,
                second: from_point(*second)?,
            },
            ClipBoundaryDto::Polygon { points } => ImageClipBoundary::Polygon(
                points
                    .iter()
                    .map(|p| from_point(*p))
                    .collect::<Result<_, _>>()?,
            ),
        })
    }
}
