//! `IMAGEATTACH` and `-IMAGE`: place a raster picture in the drawing.
//! `IMAGEATTACH` opens the Attach Image dialog; `-IMAGE` asks the file on the
//! command line. Either way the header is read (never the pixels: they are
//! painted later), and the insertion point, scale factor and rotation are
//! asked as `XATTACH` asks them when the dialog leaves them on-screen.
//!
//! A file already attached under the same saved path is not defined twice:
//! the new picture shares its definition.

use std::path::{Path, PathBuf};

use opendraft_commands::{
    Cancelled, Command, Editor, NumberOptions, Options, Place, PointOptions, ReorderObjects,
    SetRasterDefinitions, Wording,
};
use opendraft_core::{
    attach_pixel_size, Entity, ImageAttachDraft, ImageEntity, Point, RasterImageDef,
    RasterImageDefId, RasterResolutionUnits, XrefPathType,
};
use opendraft_ui::key;

use crate::state::AppState;
use crate::xref_defaults::defaults_of;
use crate::xref_source::source_problem;

/// The commands, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    let mut all = vec![
        Command::new("raster.attach", "IMAGEATTACH", |s: &mut AppState| {
            s.start_command("IMAGEATTACH", image_attach)
        })
        .checked(|s| s.is_running("IMAGEATTACH"))
        .transparent(),
        Command::new("raster.attach_line", "-IMAGE", |s: &mut AppState| {
            s.start_command("-IMAGE", image_attach_line)
        })
        .checked(|s| s.is_running("-IMAGE"))
        .transparent(),
        Command::new("raster.clip", "IMAGECLIP", |s: &mut AppState| {
            s.start_command("IMAGECLIP", crate::image_clip_cmd::image_clip)
        })
        .checked(|s| s.is_running("IMAGECLIP"))
        .transparent(),
    ];
    all.push(Command::new(
        "raster.manager",
        "IMAGE",
        |s: &mut AppState| {
            s.command_dialogs.image_manager = Some(Default::default());
        },
    ));
    all.extend(crate::image_adjust_cmd::commands());
    all.extend(crate::image_clean_cmd::commands());
    all.extend(crate::align_cmd::commands());
    all.extend(crate::image_trace_cmd::commands());
    all.extend(crate::image_transparency_cmd::commands());
    all.extend(crate::image_display_cmd::commands());
    all
}

/// `IMAGEATTACH`: the Attach Image dialog asks for the file, its name and
/// path type, and where to put it; whatever is left "on-screen" is asked in
/// the drawing.
pub(crate) fn image_attach(ed: &mut Editor) -> Result<(), Cancelled> {
    let draft = ImageAttachDraft {
        source_path: String::new(),
        name: String::new(),
        path_type: defaults_of(ed).path_type,
        insertion: None,
        scale: None,
        rotation: None,
    };
    let draft = ed.ask_image_attach(draft)?;
    let dir = crate::xref_cmd::host_dir(ed);
    let Some(source) = open_source(ed, &draft.source_path, dir.as_deref(), draft.path_type)? else {
        return Ok(());
    };
    let at = match draft.insertion {
        Some(at) => at,
        None => ed.get_point(PointOptions::new(key!("Specify insertion point")))?,
    };
    let factor = match draft.scale {
        Some(factor) => factor,
        None => ed.get_number(NumberOptions::new(key!("Specify scale factor")).default(1.0))?,
    };
    let rotation = match draft.rotation {
        Some(angle) => angle,
        None => ed.get_angle(NumberOptions::new(key!("Specify rotation angle")).default(0.0))?,
    };
    let name = Some(draft.name.trim().to_owned());
    place(ed, source, name, at, factor, rotation)
}

/// `-IMAGE`: the same on the command line, asking for the file first.
pub(crate) fn image_attach_line(ed: &mut Editor) -> Result<(), Cancelled> {
    let dir = crate::xref_cmd::host_dir(ed);
    let path_type = defaults_of(ed).path_type;
    let typed = ed.get_string(Options::<String>::new(key!(
        "Enter name of image file to attach"
    )))?;
    let Some(source) = open_source(ed, &typed, dir.as_deref(), path_type)? else {
        return Ok(());
    };
    let at = ed.get_point(PointOptions::new(key!("Specify insertion point")))?;
    let factor = ed.get_number(NumberOptions::new(key!("Specify scale factor")).default(1.0))?;
    let rotation = ed.get_angle(NumberOptions::new(key!("Specify rotation angle")).default(0.0))?;
    place(ed, source, None, at, factor, rotation)
}

/// A picture file that was found and whose header was read.
struct Source {
    file: PathBuf,
    /// The path to save, as the path type makes it.
    saved: String,
    note: Option<String>,
    probe: opendraft_raster::RasterProbe,
}

/// Find the file `typed` names and read its header; says why and gives
/// `None` when it cannot be attached.
fn open_source(
    ed: &mut Editor,
    typed: &str,
    dir: Option<&str>,
    path_type: XrefPathType,
) -> Result<Option<Source>, Cancelled> {
    if let Some(problem) = source_problem(typed, dir) {
        ed.say(problem);
        return Ok(None);
    }
    let host = dir.map(Path::new);
    let file = match opendraft_files::resolve(typed.trim(), host) {
        Ok(file) => file,
        Err(why) => {
            ed.say(why.to_string());
            return Ok(None);
        }
    };
    let probe = match opendraft_raster::probe(&file) {
        Ok(probe) => probe,
        Err(why) => {
            ed.say(not_attached(&why.to_string()));
            return Ok(None);
        }
    };
    let (saved, _, note) = opendraft_files::format_saved_path(&file, host, path_type);
    Ok(Some(Source {
        file,
        saved,
        note,
        probe,
    }))
}

fn not_attached(why: &str) -> Wording {
    Wording::new(key!("The image was not attached: %{why}"), &[])
        .part("why", Wording::plain(why.to_owned()))
}

/// Add the picture at `at`, its scale and rotation, as one undo step. A file
/// already attached under the same saved path shares its definition; `name`
/// is for a new definition (the file's name when `None` or empty).
fn place(
    ed: &mut Editor,
    source: Source,
    name: Option<String>,
    at: Point,
    factor: f64,
    rotation: f64,
) -> Result<(), Cancelled> {
    let Source {
        file,
        saved,
        note,
        probe,
    } = source;
    let (insert_units, raster_units) =
        ed.read(|doc| (doc.units().insert, doc.raster_settings().user_units))?;
    let pixel = attach_pixel_size(probe.dpi, insert_units, raster_units);
    if !factor.is_finite() || factor <= 0.0 {
        ed.say(key!("The scale factor must be above zero."));
        return Ok(());
    }
    let size = (probe.width, probe.height);
    // Checked here, with a message, so the edit below cannot fail.
    let (u, v) = placement(pixel, factor, rotation);
    let mut entity = match ImageEntity::new(RasterImageDefId(0), at, u, v, size) {
        Ok(entity) => entity,
        Err(why) => {
            ed.say(not_attached(&why.to_string()));
            return Ok(());
        }
    };
    let stem = name.filter(|n| !n.is_empty()).unwrap_or_else(|| {
        file.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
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
        // A new picture goes behind the lines, as an underlay does; `DRAWORDER`
        // brings it over them.
        if let Some(added) = tx.document().objects().last().map(|o| o.id) {
            tx.perform(ReorderObjects::new(vec![added], Place::Back));
        }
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
