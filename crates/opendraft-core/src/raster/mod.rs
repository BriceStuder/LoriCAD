//! Raster images: the AutoCAD image object model, in OpenDraft's structures.
//!
//! An [`ImageEntity`] is a drawable, selectable placement of a raster file; the
//! pixels and the saved path live in a non-graphical [`RasterImageDef`], shared
//! by every entity that shows the file. This is the same relationship as a
//! block definition and a block reference.

mod attach_draft;
mod def;
mod image;
mod placement;
mod settings;
mod validate;

pub use attach_draft::ImageAttachDraft;
pub use def::{RasterImageDef, RasterImageDefId, RasterResolutionUnits};
pub use image::{ImageClip, ImageClipBoundary, ImageEntity, RasterImageError, NEUTRAL_LEVEL};
pub use placement::attach_pixel_size;
pub use settings::{ImageFrameMode, ImageQuality, RasterSettings, RasterUnits};
