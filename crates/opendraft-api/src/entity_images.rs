//! The read-side description of a placed raster image.

use opendraft_core::ImageEntity;

use crate::entity::{num, GeometryDto};

pub(crate) fn geometry(image: &ImageEntity) -> GeometryDto {
    GeometryDto::Image {
        insertion: image.insertion.into(),
        width: num(image.width_units()),
        height: num(image.height_units()),
        rotation: num(image.angle()),
        width_px: image.size_px.0,
        height_px: image.size_px.1,
        clipped: image.clipping && image.clip.is_some(),
    }
}
