//! Finding the points of a picture to snap to (the ends, corners and
//! crossings of its line work) on a thread of its own, and handing them to
//! the drawing (`Document::raster_features`), where the snap engine looks
//! for them. A picture is looked at once for each list of clean-up steps it
//! has, a few seconds after it appears, and again when it is reloaded.
//!
//! The picture is shrunk to at most 3,000 pixels on a side first, so a big
//! scan costs little, and the points are scaled back to its own pixels.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui;
use opendraft_core::{ops_key, Document, Entity, PixelOp, Point, RasterImageDefId};

use crate::state::Doc;

/// The longest side the picture is looked at in.
const SIDE: u32 = 3_000;
/// Pixels darker than this are line work.
const LEVEL: u8 = 128;
/// How far a line may stray when it is simplified, in the shrunk picture.
const TOLERANCE: f64 = 1.5;
/// Strokes shorter than this, in the shrunk picture, are specks.
const LEAST: f64 = 4.0;
/// The most points kept for one picture.
const MOST_POINTS: usize = 50_000;
/// A picture bigger than this, in pixels, is not looked at.
const MOST_PIXELS: u64 = 120_000_000;

type Key = (u64, RasterImageDefId, u64);

struct Job {
    key: Key,
    path: PathBuf,
    ops: Vec<PixelOp>,
}

struct Done {
    key: Key,
    points: Vec<Point>,
}

#[derive(Default)]
pub struct FeatureFinder {
    link: Option<(Sender<Job>, Receiver<Done>)>,
    /// Asked for already (and so not asked again until forgotten).
    asked: HashSet<Key>,
}

impl FeatureFinder {
    /// Ask for the pictures of the active drawing that have no points yet,
    /// and give what the thread has found to the drawings it was for.
    pub fn feed(&mut self, ctx: &egui::Context, docs: &mut [Doc], active: usize) {
        if let Some((_, done)) = &self.link {
            while let Ok(found) = done.try_recv() {
                let (uid, def, ops) = found.key;
                if let Some(doc) = docs.iter().find(|d| d.uid == uid) {
                    doc.session
                        .document()
                        .raster_features()
                        .insert(def, ops, found.points);
                }
                ctx.request_repaint();
            }
        }
        let Some(doc) = docs.get(active) else {
            return;
        };
        let document = doc.session.document();
        if document.raster_defs().is_empty() {
            return;
        }
        let host = doc.path.as_deref().and_then(Path::parent);
        for (def, ops) in wanted(document) {
            let key = (doc.uid, def.id, ops_key(&ops));
            if self.asked.contains(&key) || document.raster_features().has(def.id, key.2) {
                continue;
            }
            self.asked.insert(key);
            let Ok(path) = opendraft_files::resolve(&def.path, host) else {
                continue;
            };
            if self.link.is_none() {
                self.link = start(ctx.clone());
            }
            if let Some((jobs, _)) = &self.link {
                let _ = jobs.send(Job { key, path, ops });
            }
        }
    }

    /// Look again at a definition: its file or its steps changed.
    pub fn forget(&mut self, uid: u64, def: RasterImageDefId) {
        self.asked.retain(|(u, d, _)| !(*u == uid && *d == def));
    }
}

/// The loaded pictures the drawing shows, each with its steps, once for each
/// list of steps.
fn wanted(document: &Document) -> Vec<(opendraft_core::RasterImageDef, Vec<PixelOp>)> {
    let mut seen: HashSet<(RasterImageDefId, u64)> = HashSet::new();
    let mut found = Vec::new();
    for object in document.objects() {
        let Entity::Image(image) = &object.entity else {
            continue;
        };
        let Some(def) = document.raster_def(image.def).filter(|d| d.loaded) else {
            continue;
        };
        if u64::from(def.size_px.0) * u64::from(def.size_px.1) > MOST_PIXELS {
            continue;
        }
        if seen.insert((def.id, ops_key(&image.ops))) {
            found.push((def.clone(), image.ops.clone()));
        }
    }
    found
}

fn start(ctx: egui::Context) -> Option<(Sender<Job>, Receiver<Done>)> {
    let (jobs, wanted) = channel::<Job>();
    let (finished, done) = channel::<Done>();
    std::thread::Builder::new()
        .name("opendraft-raster-features".into())
        .spawn(move || {
            while let Ok(job) = wanted.recv() {
                let points = find(&job.path, &job.ops).unwrap_or_default();
                if finished
                    .send(Done {
                        key: job.key,
                        points,
                    })
                    .is_err()
                {
                    break;
                }
                ctx.request_repaint();
            }
        })
        .ok()?;
    Some((jobs, done))
}

/// The points of the picture in `path` after its steps, in its own pixels
/// (up from the lower left corner).
fn find(path: &Path, ops: &[PixelOp]) -> Option<Vec<Point>> {
    let bitmap = opendraft_raster::decode(path).ok()?;
    let (full_w, full_h) = (f64::from(bitmap.width()), f64::from(bitmap.height()));
    let bitmap = opendraft_files::apply_pixel_ops(&bitmap, ops).downsampled(SIDE);
    let (w, h) = (f64::from(bitmap.width()), f64::from(bitmap.height()));
    let found = opendraft_raster::features(
        bitmap.rgba(),
        bitmap.width(),
        bitmap.height(),
        (LEVEL, TOLERANCE, LEAST),
    );
    Some(
        found
            .into_iter()
            .take(MOST_POINTS)
            .map(|(x, y)| Point::new(x * full_w / w, full_h - y * full_h / h))
            .collect(),
    )
}

impl crate::state::AppState {
    /// Give the open drawing's view its pictures and find their snap points.
    pub fn feed_rasters(&mut self, ctx: &egui::Context) {
        self.rasters.feed(ctx, &mut self.docs, self.active);
        self.raster_features.feed(ctx, &mut self.docs, self.active);
    }
}

#[cfg(test)]
#[path = "raster_features_tests.rs"]
mod tests;
