//! `IMAGECLEAN` and `IMAGEDESKEW`: clean up and square a scanned picture
//! without touching its file.
//!
//! `IMAGECLEAN` adds a step to the picture's list (`PixelOp`): Despeckle,
//! Invert, Threshold, Smooth, Grey or Erase; Undo takes the last off and
//! Reset all of them. The steps run on the file's own pixels each time it is
//! read, so each can be taken off. `IMAGEDESKEW` measures how far the page is
//! turned from square (`opendraft_raster::estimate_skew`) and turns the
//! picture by the opposite about its middle.

use std::path::Path;

use opendraft_commands::{Cancelled, Command, Editor, NumberOptions, Options, Wording};
use opendraft_core::{Entity, EntityId, ImageEntity, PixelOp, Point, MAX_PIXEL_OPS, MAX_SPECK};
use opendraft_ui::key;

use crate::image_clip_cmd::{change, polygon, rectangle, select_pictures};
use crate::state::AppState;

/// What a ribbon button asks `IMAGECLEAN` for without the menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Despeckle,
    Invert,
    Threshold,
    Erase,
}

macro_rules! choice {
    ($id:literal, $label:literal, $step:expr) => {
        Command::new($id, $label, |s: &mut AppState| {
            s.start_command("IMAGECLEAN", |ed| image_clean(ed, Some($step)))
        })
        .checked(|s| s.is_running("IMAGECLEAN"))
        .transparent()
    };
}

/// The commands, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("raster.clean", "IMAGECLEAN", |s: &mut AppState| {
            s.start_command("IMAGECLEAN", |ed| image_clean(ed, None))
        })
        .checked(|s| s.is_running("IMAGECLEAN"))
        .transparent(),
        choice!("raster.despeckle", "Despeckle", Step::Despeckle),
        choice!("raster.invert", "Invert", Step::Invert),
        choice!("raster.threshold", "Threshold", Step::Threshold),
        choice!("raster.erase", "Erase", Step::Erase),
        Command::new("raster.deskew", "IMAGEDESKEW", |s: &mut AppState| {
            s.start_command("IMAGEDESKEW", image_deskew)
        })
        .checked(|s| s.is_running("IMAGEDESKEW"))
        .transparent(),
    ]
}

/// What `IMAGECLEAN` is to do to the selected pictures.
enum Edit {
    Add(PixelOp),
    /// An area to erase, picked in the drawing and mapped to each picture.
    Erase {
        world: Vec<Point>,
        outside: bool,
    },
    Undo,
    Reset,
}

pub(crate) fn image_clean(ed: &mut Editor, step: Option<Step>) -> Result<(), Cancelled> {
    let pictures = select_pictures(ed, key!("Select image to clean up"))?;
    if pictures.is_empty() {
        ed.say(key!("Select an image: only a picture can be cleaned up."));
        return Ok(());
    }
    let step = match step {
        Some(step) => step,
        None => {
            let options = Options::<String>::new(key!("Enter clean-up option"))
                .keyword("Despeckle", "D")
                .keyword("Invert", "I")
                .keyword("Threshold", "T")
                .keyword("Smooth", "S")
                .keyword("Grey", "G")
                .keyword("Erase", "E")
                .keyword("Undo", "U")
                .keyword("Reset", "R")
                .default("Despeckle".to_owned());
            match ed.get_keyword(options)?.as_str() {
                "Invert" => Step::Invert,
                "Threshold" => Step::Threshold,
                "Erase" => Step::Erase,
                "Smooth" => return apply(ed, &pictures, Edit::Add(PixelOp::Smooth)),
                "Grey" => return apply(ed, &pictures, Edit::Add(PixelOp::Grey)),
                "Undo" => return apply(ed, &pictures, Edit::Undo),
                "Reset" => return apply(ed, &pictures, Edit::Reset),
                _ => Step::Despeckle,
            }
        }
    };
    let edit = match step {
        Step::Invert => Edit::Add(PixelOp::Invert),
        Step::Despeckle => {
            let options = NumberOptions::new(key!("Enter the largest speck to remove, in pixels"))
                .default(4.0);
            let size = ed.get_number(options)?;
            if !(size.fract() == 0.0 && (1.0..=f64::from(MAX_SPECK)).contains(&size)) {
                ed.say(key!(
                    "The speck size must be a whole number of pixels, 1 or more."
                ));
                return Ok(());
            }
            Edit::Add(PixelOp::Despeckle(size as u32))
        }
        Step::Threshold => {
            let options =
                NumberOptions::new(key!("Enter the threshold level, 0 to 255")).default(128.0);
            let level = ed.get_number(options)?;
            if !(level.fract() == 0.0 && (0.0..=255.0).contains(&level)) {
                ed.say(key!("The threshold must be a whole number from 0 to 255."));
                return Ok(());
            }
            Edit::Add(PixelOp::Threshold(level as u8))
        }
        Step::Erase => {
            let mut outside = false;
            let world = loop {
                let options = Options::<String>::new(key!("Enter erase area type"))
                    .keyword("Polygonal", "P")
                    .keyword("Rectangular", "R")
                    .keyword("Outside", "O")
                    .default("Rectangular".to_owned());
                match ed.get_keyword(options)?.as_str() {
                    "Outside" => {
                        outside = !outside;
                        ed.say(if outside {
                            key!("What is outside the area will be erased.")
                        } else {
                            key!("What is inside the area will be erased.")
                        });
                    }
                    "Polygonal" => break polygon(ed)?,
                    _ => break rectangle(ed)?,
                }
            };
            if world.len() < 3 {
                ed.say(key!(
                    "An erase area needs at least three points enclosing an area."
                ));
                return Ok(());
            }
            Edit::Erase { world, outside }
        }
    };
    apply(ed, &pictures, edit)
}

/// Make the edit to each picture's step list, as one undo step.
fn apply(ed: &mut Editor, pictures: &[EntityId], edit: Edit) -> Result<(), Cancelled> {
    let title = match &edit {
        Edit::Add(_) | Edit::Erase { .. } => "Clean up image",
        Edit::Undo => "Undo image clean-up",
        Edit::Reset => "Reset image clean-up",
    };
    let done = change(ed, title, pictures, move |image| {
        let mut ops = image.ops.clone();
        match &edit {
            Edit::Add(op) => ops.push(op.clone()),
            Edit::Erase { world, outside } => {
                let polygon: Option<Vec<Point>> =
                    world.iter().map(|p| image.pixel_from_world(*p)).collect();
                ops.push(PixelOp::Erase {
                    polygon: polygon?,
                    outside: *outside,
                });
            }
            Edit::Undo => {
                ops.pop()?;
            }
            Edit::Reset => {
                if ops.is_empty() {
                    return None;
                }
                ops.clear();
            }
        }
        (ops.len() <= MAX_PIXEL_OPS).then(|| ImageEntity {
            ops,
            ..image.clone()
        })
    })?;
    if done == 0 {
        ed.say(key!(
            "Nothing was changed: a step may be out of range or there is none to take off."
        ));
    } else {
        ed.say(Wording::count(
            done,
            key!("Cleaned up %{count} image."),
            key!("Cleaned up %{count} images."),
        ));
    }
    Ok(())
}

/// What `IMAGEDESKEW` needs of a picture to measure it.
struct Measured {
    id: EntityId,
    path: String,
    ops: Vec<PixelOp>,
    name: String,
    /// The picture is mirrored, so its turn reads the other way.
    mirrored: bool,
    middle: Point,
}

pub(crate) fn image_deskew(ed: &mut Editor) -> Result<(), Cancelled> {
    let pictures = select_pictures(ed, key!("Select image to deskew"))?;
    let ids = pictures.clone();
    let found: Vec<Measured> = ed.read(move |doc| {
        ids.iter()
            .filter_map(|id| {
                let Entity::Image(image) = &doc.object(*id)?.entity else {
                    return None;
                };
                let def = doc.raster_def(image.def)?;
                let [a, _, c, _] = image.corners();
                Some(Measured {
                    id: *id,
                    path: def.path.clone(),
                    ops: image.ops.clone(),
                    name: def.name.clone(),
                    mirrored: image.u.x * image.v.y - image.u.y * image.v.x < 0.0,
                    middle: Point::new((a.x + c.x) / 2.0, (a.y + c.y) / 2.0),
                })
            })
            .collect()
    })?;
    if found.is_empty() {
        ed.say(key!("Select an image: only a picture can be deskewed."));
        return Ok(());
    }
    let host = crate::xref_cmd::host_dir(ed);
    let mut turns: Vec<(EntityId, Point, f64)> = Vec::new();
    for picture in found {
        match measure(&picture, host.as_deref()) {
            Ok(Some(degrees)) if degrees.abs() >= 0.05 => {
                let turn = if picture.mirrored { degrees } else { -degrees };
                turns.push((picture.id, picture.middle, turn.to_radians()));
                ed.say(
                    Wording::new(
                        key!("%{name} is turned %{degrees} degrees; turning it back."),
                        &[("degrees", &format!("{degrees:.2}"))],
                    )
                    .part("name", Wording::plain(picture.name)),
                );
            }
            Ok(Some(_)) => ed.say(
                Wording::new(key!("%{name} is already square."), &[])
                    .part("name", Wording::plain(picture.name)),
            ),
            Ok(None) => ed.say(
                Wording::new(key!("No skew could be found in %{name}."), &[])
                    .part("name", Wording::plain(picture.name)),
            ),
            Err(why) => ed.say(Wording::plain(why)),
        }
    }
    if turns.is_empty() {
        return Ok(());
    }
    ed.transaction("Deskew image", move |tx| {
        for (id, middle, angle) in turns {
            tx.modify(id, move |e| match e {
                Entity::Image(image) => Entity::Image(Box::new(image.rotated(middle, angle))),
                other => other.clone(),
            });
        }
        Ok(())
    })?;
    Ok(())
}

/// The picture's skew in degrees, or why it could not be measured. The
/// measure is made on the cleaned picture, shrunk to a size that is quick.
fn measure(picture: &Measured, host: Option<&str>) -> Result<Option<f64>, String> {
    let file =
        opendraft_files::resolve(&picture.path, host.map(Path::new)).map_err(|e| e.to_string())?;
    let bitmap = opendraft_raster::decode(&file).map_err(|e| e.to_string())?;
    let bitmap = opendraft_files::apply_pixel_ops(&bitmap, &picture.ops).downsampled(1500);
    Ok(opendraft_raster::estimate_skew(
        bitmap.rgba(),
        bitmap.width(),
        bitmap.height(),
    ))
}

#[cfg(test)]
#[path = "image_clean_cmd_tests.rs"]
mod tests;
