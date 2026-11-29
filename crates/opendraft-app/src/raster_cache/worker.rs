//! The worker thread of the picture cache: it reads, shrinks and converts one
//! picture at a time, so the UI thread only uploads what it has finished.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::SystemTime;

use eframe::egui;
use opendraft_canvas::ImageKey;

pub(super) type Key = (u64, ImageKey);

pub(super) struct Job {
    pub(super) key: Key,
    pub(super) generation: u64,
    pub(super) path: PathBuf,
    pub(super) side: u32,
    /// The clean-up steps of the picture, applied to the file's own pixels.
    pub(super) ops: std::sync::Arc<Vec<opendraft_core::PixelOp>>,
}

pub(super) struct Loaded {
    pub(super) image: egui::ColorImage,
    pub(super) bitonal: bool,
}

pub(super) struct Done {
    pub(super) key: Key,
    pub(super) generation: u64,
    pub(super) result: Result<Loaded, String>,
}

/// A file as it was when it was read: a change in either is a new picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stamp {
    pub(super) modified: Option<SystemTime>,
    pub(super) len: u64,
}

pub(super) fn stamp_of(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    Some(Stamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

pub(super) struct Link {
    pub(super) jobs: Sender<Job>,
    pub(super) done: Receiver<Done>,
}

pub(super) fn start(ctx: egui::Context) -> Option<Link> {
    let (jobs, wanted) = channel::<Job>();
    let (finished, done) = channel::<Done>();
    std::thread::Builder::new()
        .name("opendraft-raster".into())
        .spawn(move || {
            while let Ok(job) = wanted.recv() {
                let result = load(&job.path, job.side, job.key.1, &job.ops);
                let sent = finished.send(Done {
                    key: job.key,
                    generation: job.generation,
                    result,
                });
                if sent.is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        })
        .ok()?;
    Some(Link { jobs, done })
}

/// Read, shrink, adjust and convert one picture.
pub(super) fn load(
    path: &Path,
    side: u32,
    key: ImageKey,
    ops: &[opendraft_core::PixelOp],
) -> Result<Loaded, String> {
    let bitmap = opendraft_raster::decode(path).map_err(|e| e.to_string())?;
    let bitmap = opendraft_files::apply_pixel_ops(&bitmap, ops);
    let small = bitmap.downsampled(side);
    let size = [small.width() as usize, small.height() as usize];
    let image = if key.is_plain() {
        egui::ColorImage::from_rgba_unmultiplied(size, small.rgba())
    } else {
        let mut pixels = small.rgba().to_vec();
        // Only a black-and-white picture has a background to clear.
        if key.transparent && small.is_bitonal() {
            opendraft_raster::clear_background(&mut pixels);
        }
        opendraft_raster::adjust_rgba(&mut pixels, key.brightness, key.contrast);
        egui::ColorImage::from_rgba_unmultiplied(size, &pixels)
    };
    Ok(Loaded {
        image,
        bitonal: small.is_bitonal(),
    })
}
