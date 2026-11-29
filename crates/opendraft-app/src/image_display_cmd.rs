//! `IMAGEFRAME` and `IMAGEQUALITY`: how the drawing shows its pictures.
//!
//! The frame setting is 0 (no frame: a picture cannot be clicked, and its
//! frame shows only while it is selected), 1 (frame shown and plotted) or 2
//! (frame shown, not plotted). Pictures are not plotted yet, so 1 and 2
//! look alike for now. The quality is High or Draft: Draft keeps a smaller
//! copy of each picture in memory and draws faster.
//!
//! Both are saved in the drawing and are one undo step; the system variables
//! `IMAGEFRAME` and `IMAGEQUALITY` (see `sysvars.rs`) set the same things.

use opendraft_commands::{
    Cancelled, Command, Editor, NumberOptions, Options, SetRasterSettings, Wording,
};
use opendraft_core::{ImageFrameMode, ImageQuality};
use opendraft_ui::key;

use crate::state::AppState;

/// The commands, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("raster.frame", "IMAGEFRAME", |s: &mut AppState| {
            s.start_command("IMAGEFRAME", image_frame)
        })
        .checked(|s| s.is_running("IMAGEFRAME"))
        .transparent(),
        Command::new("raster.quality", "IMAGEQUALITY", |s: &mut AppState| {
            s.start_command("IMAGEQUALITY", image_quality)
        })
        .checked(|s| s.is_running("IMAGEQUALITY"))
        .transparent(),
    ]
}

pub(crate) fn image_frame(ed: &mut Editor) -> Result<(), Cancelled> {
    let current = ed.read(|doc| doc.raster_settings().frame)?;
    let value = ed.get_number(
        NumberOptions::new(key!("Enter image frame setting [0/1/2]"))
            .default(f64::from(current.code())),
    )?;
    let mode = if value.fract() == 0.0 && (0.0..=2.0).contains(&value) {
        ImageFrameMode::from_code(value as u8)
    } else {
        None
    };
    let Some(mode) = mode else {
        ed.say(key!("The image frame setting must be 0, 1 or 2."));
        return Ok(());
    };
    set(ed, "Image frame", move |settings| settings.frame = mode)?;
    if mode == ImageFrameMode::Hidden {
        ed.say(key!(
            "Image frames are hidden: a picture is selected with a window, or with ALL."
        ));
    }
    Ok(())
}

pub(crate) fn image_quality(ed: &mut Editor) -> Result<(), Cancelled> {
    let current = ed.read(|doc| doc.raster_settings().quality)?;
    let options = Options::<String>::new(key!("Enter image quality setting"))
        .keyword("High", "H")
        .keyword("Draft", "D")
        .default(
            match current {
                ImageQuality::High => "High",
                ImageQuality::Draft => "Draft",
            }
            .to_owned(),
        );
    let quality = match ed.get_keyword(options)?.as_str() {
        "Draft" => ImageQuality::Draft,
        _ => ImageQuality::High,
    };
    set(ed, "Image quality", move |settings| {
        settings.quality = quality;
    })?;
    ed.say(Wording::plain(match quality {
        ImageQuality::High => key!("Pictures are shown at high quality.").to_owned(),
        ImageQuality::Draft => key!("Pictures are shown at draft quality.").to_owned(),
    }));
    Ok(())
}

/// Change the drawing's raster settings as one undo step; nothing is done
/// when they come out the same.
fn set(
    ed: &mut Editor,
    title: &'static str,
    change: impl FnOnce(&mut opendraft_core::RasterSettings) + Send + 'static,
) -> Result<(), Cancelled> {
    ed.transaction(title, move |tx| {
        let mut settings = tx.document().raster_settings();
        let before = settings;
        change(&mut settings);
        if settings != before {
            tx.perform(SetRasterSettings::new(settings));
        }
        Ok(())
    })?;
    Ok(())
}

#[cfg(test)]
#[path = "image_display_cmd_tests.rs"]
mod tests;
