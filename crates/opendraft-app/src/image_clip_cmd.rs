//! `IMAGECLIP`: a boundary that limits how much of a raster picture shows.
//!
//! A new boundary is picked in the drawing and stored in the picture's own
//! pixel coordinates, so it moves, turns and scales with the picture. ON and
//! OFF keep the boundary and show or hide the clipped part; Delete removes it.
//! Outside mode (the default) hides what lies outside the boundary; Invert
//! clip hides what lies inside it.

use opendraft_commands::{Answer, Cancelled, Editor, Options, PointOptions, Wording};
use opendraft_core::{Entity, EntityId, ImageClip, ImageClipBoundary, ImageEntity, Point};
use opendraft_ui::key;

/// The most corners a polygon is asked for; the picture's own limit is the
/// same (`opendraft_core::ImageEntity::validate` says no to more).
const MOST_CORNERS: usize = 4_096;

/// How close two pixel coordinates must be to count as the same line.
const ALIGNED: f64 = 1e-6;

/// The command: select pictures, then choose what to do with the boundary.
pub(crate) fn image_clip(ed: &mut Editor) -> Result<(), Cancelled> {
    let pictures = select_pictures(ed, key!("Select image to clip"))?;
    if pictures.is_empty() {
        ed.say(key!("Select an image: only a picture has a clip boundary."));
        return Ok(());
    }
    let options = Options::<String>::new(key!("Enter image clipping option"))
        .keyword("ON", "ON")
        .keyword("OFF", "OF")
        .keyword("Delete", "D")
        .keyword("New boundary", "N")
        .default("New boundary".to_owned());
    match ed.get_keyword(options)?.as_str() {
        "ON" => switch(ed, &pictures, true),
        "OFF" => switch(ed, &pictures, false),
        "Delete" => delete(ed, &pictures),
        _ => new_boundary(ed, &pictures),
    }
}

/// The pictures among the preselected objects, or else among those the user
/// selects (`message` is the prompt).
pub(crate) fn select_pictures(ed: &mut Editor, message: &str) -> Result<Vec<EntityId>, Cancelled> {
    let chosen = ed.pickset_or_select(message)?;
    ed.read(move |doc| {
        chosen
            .into_iter()
            .filter(|id| matches!(doc.object(*id).map(|o| &o.entity), Some(Entity::Image(_))))
            .collect()
    })
}

/// Show or hide the clipped part, keeping the boundary.
fn switch(ed: &mut Editor, pictures: &[EntityId], on: bool) -> Result<(), Cancelled> {
    let title = if on { "Clip on" } else { "Clip off" };
    let done = change(ed, title, pictures, move |image| {
        (image.clip.is_some() && image.clipping != on).then(|| ImageEntity {
            clipping: on,
            ..image.clone()
        })
    })?;
    if done == 0 {
        ed.say(key!("The selected images have no clip boundary to change."));
    }
    Ok(())
}

/// Remove the boundary from the selected pictures.
fn delete(ed: &mut Editor, pictures: &[EntityId]) -> Result<(), Cancelled> {
    let done = change(ed, "Delete clip boundary", pictures, |image| {
        image.clip.is_some().then(|| ImageEntity {
            clip: None,
            clipping: false,
            ..image.clone()
        })
    })?;
    if done == 0 {
        ed.say(key!("The selected images have no clip boundary."));
    }
    Ok(())
}

/// Pick a new boundary: two corners, or a polygon closed with Enter.
fn new_boundary(ed: &mut Editor, pictures: &[EntityId]) -> Result<(), Cancelled> {
    let ids = pictures.to_vec();
    let has_one = ed.read(move |doc| {
        ids.iter().any(|id| {
            matches!(doc.object(*id).map(|o| &o.entity),
                Some(Entity::Image(image)) if image.clip.is_some())
        })
    })?;
    if has_one {
        let ask = Options::<String>::new(key!("Delete old boundary?"))
            .keyword("No", "N")
            .keyword("Yes", "Y")
            .default("Yes".to_owned());
        if ed.get_keyword(ask)? == "No" {
            return Ok(());
        }
    }
    let mut inside = false;
    let (world, rectangular) = loop {
        let options = Options::<String>::new(key!("Enter clipping type"))
            .keyword("Polygonal", "P")
            .keyword("Rectangular", "R")
            .keyword("Invert clip", "I")
            .default("Rectangular".to_owned());
        match ed.get_keyword(options)?.as_str() {
            "Invert clip" => {
                inside = !inside;
                ed.say(if inside {
                    key!("The picture inside the boundary will be hidden.")
                } else {
                    key!("The picture outside the boundary will be hidden.")
                });
            }
            "Polygonal" => break (polygon(ed)?, false),
            _ => break (rectangle(ed)?, true),
        }
    };
    if world.len() < 3 {
        ed.say(key!(
            "A clip boundary needs at least three points enclosing an area."
        ));
        return Ok(());
    }
    let done = change(ed, "Clip image", pictures, move |image| {
        let pixels: Option<Vec<Point>> = world.iter().map(|p| image.pixel_from_world(*p)).collect();
        let boundary = boundary_of(pixels?, rectangular);
        Some(ImageEntity {
            clipping: true,
            clip: Some(ImageClip { boundary, inside }),
            ..image.clone()
        })
    })?;
    if done == 0 {
        ed.say(key!("The boundary is not usable for the selected images."));
    } else {
        ed.say(Wording::count(
            done,
            key!("Clipped %{count} image."),
            key!("Clipped %{count} images."),
        ));
    }
    Ok(())
}

/// A rectangle in the picture's pixels when the picked rectangle is square
/// with them, else the same corners as a polygon.
fn boundary_of(mut pixels: Vec<Point>, rectangle: bool) -> ImageClipBoundary {
    pixels.dedup();
    if pixels.len() > 1 && pixels.first() == pixels.last() {
        pixels.pop();
    }
    if rectangle && pixels.len() == 4 {
        let [a, b, c, d] = [pixels[0], pixels[1], pixels[2], pixels[3]];
        let same = |x: f64, y: f64| (x - y).abs() < ALIGNED;
        let square = (same(a.y, b.y) && same(b.x, c.x) && same(c.y, d.y) && same(d.x, a.x))
            || (same(a.x, b.x) && same(b.y, c.y) && same(c.x, d.x) && same(d.y, a.y));
        if square {
            return ImageClipBoundary::Rectangle {
                first: a,
                second: c,
            };
        }
    }
    ImageClipBoundary::Polygon(pixels)
}

/// Two opposite corners, as the four corners of the box between them.
pub(crate) fn rectangle(ed: &mut Editor) -> Result<Vec<Point>, Cancelled> {
    let first = ed.get_point(PointOptions::new(key!(
        "Specify first corner of the clip boundary"
    )))?;
    let second = ed.get_corner(first, PointOptions::new(key!("Specify opposite corner")))?;
    Ok(vec![
        first,
        Point::new(second.x, first.y),
        second,
        Point::new(first.x, second.y),
    ])
}

/// Points picked in turn until Enter closes the boundary.
pub(crate) fn polygon(ed: &mut Editor) -> Result<Vec<Point>, Cancelled> {
    let mut points = Vec::new();
    while points.len() < MOST_CORNERS {
        let prompt = if points.is_empty() {
            key!("Specify first point of the clip boundary")
        } else {
            key!("Specify next point, or press Enter to close the boundary")
        };
        match ed.ask_point(PointOptions::new(prompt))? {
            Answer::Value(point) => points.push(point),
            _ => break,
        }
    }
    Ok(points)
}

/// Replace each picture `make` has a new version of, as one undo step; how
/// many were replaced. A version that could not exist is not used.
pub(crate) fn change(
    ed: &mut Editor,
    title: &'static str,
    pictures: &[EntityId],
    make: impl Fn(&ImageEntity) -> Option<ImageEntity> + Send + 'static,
) -> Result<usize, Cancelled> {
    let ids = pictures.to_vec();
    let planned: Vec<(EntityId, ImageEntity)> = ed.read(move |doc| {
        ids.iter()
            .filter_map(|id| match doc.object(*id).map(|o| &o.entity) {
                Some(Entity::Image(image)) => make(image)
                    .filter(|next| next.validate().is_ok())
                    .map(|n| (*id, n)),
                _ => None,
            })
            .collect()
    })?;
    if planned.is_empty() {
        return Ok(0);
    }
    let count = planned.len();
    ed.transaction(title, move |tx| {
        for (id, image) in planned {
            tx.modify(id, move |_| Entity::Image(Box::new(image)));
        }
        Ok(())
    })?;
    Ok(count)
}

#[cfg(test)]
#[path = "image_clip_cmd_tests.rs"]
mod tests;
