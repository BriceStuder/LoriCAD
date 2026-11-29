//! `IMAGEADJUST` and `-IMAGEADJUST`: the brightness, contrast and fade a
//! picture shows at. `IMAGEADJUST` opens the Image Adjust dialog, with the values of
//! the first picture selected; `-IMAGEADJUST` asks on the command line. Both
//! set every selected picture and are one undo step.

use opendraft_commands::{Cancelled, Command, Editor, NumberOptions, Options, Wording};
use opendraft_core::{Entity, EntityId, ImageAdjustDraft, ImageEntity};
use opendraft_ui::key;

use crate::image_clip_cmd::{change, select_pictures};
use crate::state::AppState;

/// The commands, for the command table.
pub fn commands() -> Vec<Command<AppState>> {
    vec![
        Command::new("raster.adjust", "IMAGEADJUST", |s: &mut AppState| {
            s.start_command("IMAGEADJUST", image_adjust)
        })
        .checked(|s| s.is_running("IMAGEADJUST"))
        .transparent(),
        Command::new("raster.adjust_line", "-IMAGEADJUST", |s: &mut AppState| {
            s.start_command("-IMAGEADJUST", image_adjust_line)
        })
        .checked(|s| s.is_running("-IMAGEADJUST"))
        .transparent(),
    ]
}

/// The levels and file of the first of `pictures`, for a dialog to open on.
fn first_of(ed: &mut Editor, pictures: &[EntityId]) -> Result<Option<ImageAdjustDraft>, Cancelled> {
    let first = pictures.first().copied();
    ed.read(move |doc| {
        let Entity::Image(image) = doc.object(first?)?.entity.clone() else {
            return None;
        };
        Some(ImageAdjustDraft {
            file: doc.raster_def(image.def)?.path.clone(),
            brightness: image.brightness,
            contrast: image.contrast,
            fade: image.fade,
        })
    })
}

/// `IMAGEADJUST`: the dialog.
pub(crate) fn image_adjust(ed: &mut Editor) -> Result<(), Cancelled> {
    let pictures = select_pictures(ed, key!("Select image to adjust"))?;
    let Some(draft) = first_of(ed, &pictures)? else {
        ed.say(key!("Select an image: only a picture can be adjusted."));
        return Ok(());
    };
    let draft = ed.ask_image_adjust(draft)?;
    let levels = Levels {
        brightness: draft.brightness,
        contrast: draft.contrast,
        fade: draft.fade,
    };
    apply(ed, &pictures, levels)
}

/// The three levels a picture is shown at.
#[derive(Clone, Copy)]
struct Levels {
    brightness: u8,
    contrast: u8,
    fade: u8,
}

/// `-IMAGEADJUST`: one value, asked on the command line.
pub(crate) fn image_adjust_line(ed: &mut Editor) -> Result<(), Cancelled> {
    let pictures = select_pictures(ed, key!("Select image to adjust"))?;
    let Some(current) = first_of(ed, &pictures)? else {
        ed.say(key!("Select an image: only a picture can be adjusted."));
        return Ok(());
    };
    let options = Options::<String>::new(key!("Enter image option"))
        .keyword("Brightness", "B")
        .keyword("Contrast", "C")
        .keyword("Fade", "F")
        .default("Brightness".to_owned());
    let mut levels = Levels {
        brightness: current.brightness,
        contrast: current.contrast,
        fade: current.fade,
    };
    let chosen = ed.get_keyword(options)?;
    let (prompt, now) = match chosen.as_str() {
        "Contrast" => (key!("Enter contrast value"), levels.contrast),
        "Fade" => (key!("Enter fade value"), levels.fade),
        _ => (key!("Enter brightness value"), levels.brightness),
    };
    let Some(value) = level(ed, prompt, now)? else {
        return Ok(());
    };
    match chosen.as_str() {
        "Contrast" => levels.contrast = value,
        "Fade" => levels.fade = value,
        _ => levels.brightness = value,
    }
    apply(ed, &pictures, levels)
}

/// A level from 0 to 100; says so and gives `None` for anything else.
fn level(ed: &mut Editor, prompt: &str, current: u8) -> Result<Option<u8>, Cancelled> {
    let value = ed.get_number(NumberOptions::new(prompt).default(f64::from(current)))?;
    if value.is_finite() && (0.0..=100.0).contains(&value) {
        Ok(Some(value.round() as u8))
    } else {
        ed.say(key!(
            "Brightness, contrast and fade must be between 0 and 100."
        ));
        Ok(None)
    }
}

/// Set the levels of `pictures`.
fn apply(ed: &mut Editor, pictures: &[EntityId], levels: Levels) -> Result<(), Cancelled> {
    let Levels {
        brightness,
        contrast,
        fade,
    } = levels;
    let done = change(ed, "Adjust image", pictures, move |image| {
        let same =
            image.brightness == brightness && image.contrast == contrast && image.fade == fade;
        (!same).then(|| ImageEntity {
            brightness,
            contrast,
            fade,
            ..image.clone()
        })
    })?;
    if done > 0 {
        ed.say(Wording::count(
            done,
            key!("Adjusted %{count} image."),
            key!("Adjusted %{count} images."),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "image_adjust_cmd_tests.rs"]
mod tests;
