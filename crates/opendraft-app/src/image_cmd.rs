//! `IMAGEATTACH`: place a raster picture in the drawing. The file is named on
//! the command line, its header is read (never its pixels: they are painted
//! later), and the insertion point, scale factor and rotation are asked as
//! `XATTACH` asks them. The picture is attached at its real size when it
//! carries its resolution (`opendraft_core::attach_pixel_size`).
//!
//! A file already attached under the same saved path is not defined twice:
//! the new picture shares its definition.

use std::path::Path;

use opendraft_commands::{
    Cancelled, Command, Editor, NumberOptions, Options, PointOptions, SetRasterDefinitions, Wording,
};
use opendraft_core::{
    attach_pixel_size, Entity, ImageEntity, Point, RasterImageDef, RasterImageDefId,
    RasterResolutionUnits,
};
use opendraft_ui::key;

use crate::state::AppState;
use crate::xref_defaults::defaults_of;
use crate::xref_source::source_problem;

/// The commands, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("raster.attach", "IMAGEATTACH", |s: &mut AppState| {
            s.start_command("IMAGEATTACH", image_attach)
        })
        .checked(|s| s.is_running("IMAGEATTACH"))
        .transparent(),
        Command::new("raster.clip", "IMAGECLIP", |s: &mut AppState| {
            s.start_command("IMAGECLIP", crate::image_clip_cmd::image_clip)
        })
        .checked(|s| s.is_running("IMAGECLIP"))
        .transparent(),
    ]
}

pub(crate) fn image_attach(ed: &mut Editor) -> Result<(), Cancelled> {
    let dir = crate::xref_cmd::host_dir(ed);
    let host = dir.as_deref().map(Path::new);
    let path_type = defaults_of(ed).path_type;
    let typed = ed.get_string(Options::<String>::new(key!(
        "Enter name of image file to attach"
    )))?;
    if let Some(problem) = source_problem(&typed, dir.as_deref()) {
        ed.say(problem);
        return Ok(());
    }
    let file = match opendraft_files::resolve(typed.trim(), host) {
        Ok(file) => file,
        Err(why) => {
            ed.say(why.to_string());
            return Ok(());
        }
    };
    let probe = match opendraft_raster::probe(&file) {
        Ok(probe) => probe,
        Err(why) => {
            ed.say(
                Wording::new(key!("The image was not attached: %{why}"), &[])
                    .part("why", Wording::plain(why.to_string())),
            );
            return Ok(());
        }
    };
    let (saved, _, note) = opendraft_files::format_saved_path(&file, host, path_type);
    let (insert_units, raster_units) =
        ed.read(|doc| (doc.units().insert, doc.raster_settings().user_units))?;
    let pixel = attach_pixel_size(probe.dpi, insert_units, raster_units);
    let at = ed.get_point(PointOptions::new(key!("Specify insertion point")))?;
    let factor = ed.get_number(NumberOptions::new(key!("Specify scale factor")).default(1.0))?;
    if !factor.is_finite() || factor <= 0.0 {
        ed.say(key!("The scale factor must be above zero."));
        return Ok(());
    }
    let rotation = ed.get_angle(NumberOptions::new(key!("Specify rotation angle")).default(0.0))?;
    let size = (probe.width, probe.height);
    // Checked here, with a message, so the edit below cannot fail.
    let (u, v) = placement(pixel, factor, rotation);
    let trial = ImageEntity::new(RasterImageDefId(0), at, u, v, size);
    let mut entity = match trial {
        Ok(entity) => entity,
        Err(why) => {
            ed.say(
                Wording::new(key!("The image was not attached: %{why}"), &[])
                    .part("why", Wording::plain(why.to_string())),
            );
            return Ok(());
        }
    };
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let units = if probe.dpi.is_some() {
        RasterResolutionUnits::Inch
    } else {
        RasterResolutionUnits::None
    };
    let name = ed.transaction("Attach image", move |tx| {
        let doc = tx.document();
        let (id, name) = match doc.raster_def_by_path(&saved) {
            Some(def) => (def.id, def.name.clone()),
            None => {
                let id = RasterImageDefId(doc.next_raster_def_id());
                let name = doc.unique_raster_name(&stem);
                let mut defs = doc.raster_defs().to_vec();
                defs.push(RasterImageDef {
                    id,
                    name: name.clone(),
                    path: saved,
                    size_px: size,
                    pixel_size: pixel,
                    loaded: true,
                    resolution_units: units,
                });
                tx.perform(SetRasterDefinitions::new(defs, id.0.saturating_add(1)));
                (id, name)
            }
        };
        entity.def = id;
        tx.add(Entity::Image(Box::new(entity)));
        Ok(name)
    })?;
    if let Some(note) = note {
        ed.say(Wording::plain(note));
    }
    ed.say(
        Wording::new(
            key!("Attached image \"%{name}\" (%{width} x %{height} pixels)"),
            &[
                ("width", &size.0.to_string()),
                ("height", &size.1.to_string()),
            ],
        )
        .part("name", Wording::plain(name)),
    );
    Ok(())
}

/// The vectors of one pixel's width and height, turned by `rotation`, for a
/// picture whose pixels are `pixel` big attached at `factor`.
fn placement(pixel: (f64, f64), factor: f64, rotation: f64) -> (Point, Point) {
    let (sin, cos) = rotation.sin_cos();
    let (w, h) = (pixel.0 * factor, pixel.1 * factor);
    (Point::new(w * cos, w * sin), Point::new(-h * sin, h * cos))
}

#[cfg(test)]
#[path = "image_cmd_tests.rs"]
mod tests;
