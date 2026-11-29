//! `IMAGETRACE`: turn the dark line work of a picture into real lines and
//! polylines. The picture is cleaned by its steps, the dark strokes are
//! thinned to their centre lines, and each centre line becomes the fewest
//! points that stay within a pixel and a half of it, placed on the drawing
//! through the picture's own placement (so a turned or scaled picture traces
//! true). The picture stays; hide or erase it to see what was traced.

use std::path::Path;

use opendraft_commands::{Answer, Cancelled, Command, Editor, PointOptions, Wording};
use opendraft_core::{Entity, ImageEntity, PixelOp, Point};
use opendraft_ui::key;

use crate::image_clip_cmd::select_pictures;
use crate::state::AppState;

/// Pixels darker than this are line work.
const LEVEL: u8 = 128;
/// How far a traced line may stray from the pixels' centre line.
const TOLERANCE: f64 = 1.5;
/// Chains shorter than this, in pixels, are specks.
const LEAST_LENGTH: f64 = 4.0;
/// The most pixels traced at once; a bigger picture is traced by area.
const MOST_PIXELS: u64 = 40_000_000;
/// The most objects one trace may make.
const MOST_OBJECTS: usize = 20_000;

/// The command, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("raster.trace", "IMAGETRACE", |s: &mut AppState| {
            s.start_command("IMAGETRACE", image_trace)
        })
        .checked(|s| s.is_running("IMAGETRACE"))
        .transparent(),
    ]
}

/// The picture a trace works on: its placement, file and steps.
type Source = (ImageEntity, String, Vec<PixelOp>);

pub(crate) fn image_trace(ed: &mut Editor) -> Result<(), Cancelled> {
    let pictures = select_pictures(ed, key!("Select image to trace"))?;
    let first = pictures.first().copied();
    let found: Option<Source> = ed.read(move |doc| {
        let Entity::Image(image) = &doc.object(first?)?.entity else {
            return None;
        };
        let def = doc.raster_def(image.def)?;
        Some(((**image).clone(), def.path.clone(), image.ops.clone()))
    })?;
    let Some((image, path, ops)) = found else {
        ed.say(key!("Select an image: only a picture can be traced."));
        return Ok(());
    };
    // The area: two corners, or the whole picture.
    let area = match ed.ask_point(PointOptions::new(key!(
        "Specify first corner of the area to trace, or press Enter for the whole picture"
    )))? {
        Answer::Value(a) => {
            let b = ed.get_corner(a, PointOptions::new(key!("Specify opposite corner")))?;
            Some((a, b))
        }
        _ => None,
    };
    let host = crate::xref_cmd::host_dir(ed);
    let traced = match trace(&image, &path, &ops, area, host.as_deref()) {
        Ok(traced) => traced,
        Err(why) => {
            ed.say(Wording::plain(why));
            return Ok(());
        }
    };
    if traced.lines.is_empty() {
        ed.say(key!("No line work was found."));
        return Ok(());
    }
    let (count, cut) = (traced.lines.len(), traced.cut);
    ed.transaction("Trace image", move |tx| {
        for (points, closed) in traced.lines {
            let entity = if points.len() == 2 && !closed {
                Entity::Line {
                    start: points[0],
                    end: points[1],
                }
            } else {
                Entity::Polyline {
                    points,
                    closed,
                    bulges: Vec::new(),
                    widths: Vec::new(),
                }
            };
            tx.add(entity);
        }
        Ok(())
    })?;
    ed.say(Wording::count(
        count,
        key!("Traced %{count} line or polyline."),
        key!("Traced %{count} lines and polylines."),
    ));
    if cut {
        ed.say(key!(
            "The trace was stopped at the most objects it may make; trace a smaller area for the rest."
        ));
    }
    Ok(())
}

/// What a trace found.
struct Traced {
    /// Each line's points on the drawing, and whether it closes on itself.
    lines: Vec<(Vec<Point>, bool)>,
    cut: bool,
}

/// The pixels of `image` an area covers: columns and rows from the top, as
/// (left, top, right, bottom). `None` is all of it.
fn pixel_area(
    image: &ImageEntity,
    size: (usize, usize),
    area: Option<(Point, Point)>,
) -> Result<(usize, usize, usize, usize), String> {
    let (w, h) = size;
    let Some((a, b)) = area else {
        return Ok((0, 0, w, h));
    };
    let corners = [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)];
    let pixels: Option<Vec<Point>> = corners.iter().map(|p| image.pixel_from_world(*p)).collect();
    let pixels = pixels.ok_or_else(|| key!("The picture cannot be traced.").to_owned())?;
    let low = |f: fn(&Point) -> f64| pixels.iter().map(f).fold(f64::INFINITY, f64::min);
    let high = |f: fn(&Point) -> f64| pixels.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let clamp = |v: f64, limit: usize| v.clamp(0.0, limit as f64) as usize;
    // Pixel y runs up from the bottom; rows run down from the top.
    Ok((
        clamp(low(|p| p.x).floor(), w),
        clamp((h as f64 - high(|p| p.y)).floor(), h),
        clamp(high(|p| p.x).ceil(), w),
        clamp((h as f64 - low(|p| p.y)).ceil(), h),
    ))
}

/// Trace `image`'s file inside `area` (world corners) or all of it.
fn trace(
    image: &ImageEntity,
    path: &str,
    ops: &[PixelOp],
    area: Option<(Point, Point)>,
    host: Option<&str>,
) -> Result<Traced, String> {
    let file = opendraft_files::resolve(path, host.map(Path::new)).map_err(|e| e.to_string())?;
    let bitmap = opendraft_raster::decode(&file).map_err(|e| e.to_string())?;
    let bitmap = opendraft_files::apply_pixel_ops(&bitmap, ops);
    let (w, h) = (bitmap.width() as usize, bitmap.height() as usize);
    let (x0, y0, x1, y1) = pixel_area(image, (w, h), area)?;
    if x1 <= x0 || y1 <= y0 {
        return Err(key!("The area to trace does not touch the picture.").to_owned());
    }
    let (cw, ch) = (x1 - x0, y1 - y0);
    if cw as u64 * ch as u64 > MOST_PIXELS {
        return Err(
            key!("The area is too large to trace at once; pick a smaller area.").to_owned(),
        );
    }
    let mut crop = Vec::with_capacity(cw * ch * 4);
    for row in y0..y1 {
        crop.extend_from_slice(&bitmap.rgba()[(row * w + x0) * 4..(row * w + x1) * 4]);
    }
    let mut mask = opendraft_raster::dark_mask(&crop, cw as u32, ch as u32, LEVEL);
    opendraft_raster::thin(&mut mask, cw as u32, ch as u32);
    let mut lines = Vec::new();
    let mut cut = false;
    let found = opendraft_raster::chains(&mask, cw as u32, ch as u32);
    for chain in opendraft_raster::join_chains(found) {
        let length: f64 = chain
            .windows(2)
            .map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1))
            .sum();
        if length < LEAST_LENGTH {
            continue;
        }
        if lines.len() >= MOST_OBJECTS {
            cut = true;
            break;
        }
        let simple = opendraft_raster::simplify(&chain, TOLERANCE);
        let mut points: Vec<Point> = simple
            .iter()
            .map(|(x, y)| {
                // Back to the picture's pixels, up from the lower left.
                let pixel = Point::new(x0 as f64 + x, h as f64 - (y0 as f64 + y));
                image.world_from_pixel(pixel)
            })
            .collect();
        let closed = points.len() > 3 && points.first() == points.last();
        if closed {
            points.pop();
        }
        lines.push((points, closed));
    }
    Ok(Traced { lines, cut })
}

#[cfg(test)]
#[path = "image_trace_cmd_tests.rs"]
mod tests;
