//! How big a picture's texture may be.

use eframe::egui;
use opendraft_core::ImageQuality;
use opendraft_raster::{DRAFT_DOWNSAMPLE_SIDE, HIGH_DOWNSAMPLE_SIDE};

use super::TEXTURE_BUDGET;

/// The longest side a picture is shrunk to: what `IMAGEQUALITY` allows,
/// within what the graphics can hold and half the budget.
pub(super) fn side_for(ctx: &egui::Context, quality: ImageQuality) -> u32 {
    let wanted = match quality {
        ImageQuality::High => HIGH_DOWNSAMPLE_SIDE,
        ImageQuality::Draft => DRAFT_DOWNSAMPLE_SIDE,
    };
    let gpu = ctx.input(|i| i.max_texture_side).min(u32::MAX as usize) as u32;
    wanted.min(gpu.max(1)).min(side_within(TEXTURE_BUDGET / 2))
}

/// The longest side a square picture can have in `bytes` of RGBA.
pub(super) fn side_within(bytes: usize) -> u32 {
    ((bytes / 4) as f64).sqrt() as u32
}
