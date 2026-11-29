//! `IMAGEADJUST` and `-IMAGEADJUST`: the brightness and contrast a picture
//! shows at. `IMAGEADJUST` opens the Image Adjust dialog, with the values of
//! the first picture selected; `-IMAGEADJUST` asks on the command line. Both
//! set every selected picture and are one undo step. Fade is stored but not
//! painted yet, so neither asks for it.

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
    apply(ed, &pictures, draft.brightness, draft.contrast)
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
        .default("Brightness".to_owned());
    let (brightness, contrast) = (current.brightness, current.contrast);
    match ed.get_keyword(options)?.as_str() {
        "Contrast" => match level(ed, key!("Enter contrast value"), contrast)? {
            Some(value) => apply(ed, &pictures, brightness, value),
            None => Ok(()),
        },
        _ => match level(ed, key!("Enter brightness value"), brightness)? {
            Some(value) => apply(ed, &pictures, value, contrast),
            None => Ok(()),
        },
    }
}

/// A level from 0 to 100; says so and gives `None` for anything else.
fn level(ed: &mut Editor, prompt: &str, current: u8) -> Result<Option<u8>, Cancelled> {
    let value = ed.get_number(NumberOptions::new(prompt).default(f64::from(current)))?;
    if value.is_finite() && (0.0..=100.0).contains(&value) {
        Ok(Some(value.round() as u8))
    } else {
        ed.say(key!("Brightness and contrast must be between 0 and 100."));
        Ok(None)
    }
}

/// Set the levels of `pictures`.
fn apply(
    ed: &mut Editor,
    pictures: &[EntityId],
    brightness: u8,
    contrast: u8,
) -> Result<(), Cancelled> {
    let done = change(ed, "Adjust image", pictures, move |image| {
        (image.brightness != brightness || image.contrast != contrast).then(|| ImageEntity {
            brightness,
            contrast,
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
