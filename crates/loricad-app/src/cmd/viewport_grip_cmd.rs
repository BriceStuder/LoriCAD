//! Editing a viewport by a corner grip (started by
//! `AppState::start_viewport_grip`), as the grips of objects are edited
//! (`grips.rs`): a press on a corner of a viewport picked on the sheet
//! stretches it there, the opposite corner staying and the drawing staying
//! where it is on the sheet. Enter switches to Move, which takes everything
//! picked along (the viewports with their views, and the selected objects),
//! and back. The options are Base point, Copy (Move only: leave the
//! originals and add copies, again and again, until Enter or eXit) and eXit.

use loricad_canvas::ViewportGrip;
use loricad_commands::{AddCopies, Answer, Cancelled, Editor, PointOptions};
use loricad_core::{Entity, Point};
use loricad_ui::key;

use crate::viewport_frames::{outline, outlines, picked, record_move, record_viewport};

/// The command: stretch or move until the user places the result, or, in
/// Copy mode, until they leave.
pub(crate) fn edit_corner(ed: &mut Editor, grip: ViewportGrip) -> Result<(), Cancelled> {
    let found = ed.read(move |doc| doc.layout(grip.layout)?.viewport(grip.viewport).cloned())?;
    let Some(vp) = found else {
        return Ok(());
    };
    let Some(&corner) = vp.corners().get(grip.corner) else {
        return Ok(());
    };
    let picked = picked(ed)?;
    let objects = crate::modify::objects_of(ed, &picked.ids)?;
    let (mut base, mut stretching, mut copy) = (corner, true, false);
    loop {
        let options = if stretching {
            let shown = vp.clone();
            let index = grip.corner;
            PointOptions::new(key!("Specify stretch point")).ghost(move |at| {
                let to = Point::new(corner.x + at.x - base.x, corner.y + at.y - base.y);
                shown
                    .with_corner_at(index, to)
                    .map(|v| outline(&v))
                    .into_iter()
                    .collect()
            })
        } else {
            let message = if copy {
                key!("Specify move point (copy)")
            } else {
                key!("Specify move point")
            };
            let ghosts: Vec<Entity> = objects.iter().map(|o| o.entity.clone()).collect();
            let frames = picked.frames.clone();
            PointOptions::new(message).ghost_existing(move |at| {
                let (dx, dy) = (at.x - base.x, at.y - base.y);
                let moved = ghosts.iter().map(|e| e.translated(dx, dy));
                moved.chain(outlines(&frames, dx, dy)).collect()
            })
        };
        let mut options = options.base(base).keyword("Base point", "B");
        if !stretching && !copy {
            options = options.keyword("Copy", "C");
        }
        let at = match ed.ask_point(options.keyword("eXit", "X"))? {
            Answer::Value(at) => at,
            Answer::Enter if copy => return Ok(()),
            Answer::Enter => {
                stretching = !stretching;
                continue;
            }
            Answer::Keyword(k) => {
                match k.as_str() {
                    "Base point" => {
                        let ask = PointOptions::new(key!("Specify base point")).base(base);
                        base = ed.get_point(ask)?;
                    }
                    "Copy" => copy = true,
                    _ => return Ok(()),
                }
                continue;
            }
        };
        let (dx, dy) = (at.x - base.x, at.y - base.y);
        if stretching {
            let to = Point::new(corner.x + dx, corner.y + dy);
            let Some(stretched) = vp.with_corner_at(grip.corner, to) else {
                ed.say(key!("The viewport needs some size."));
                continue;
            };
            return ed.transaction("Stretch", move |tx| {
                record_viewport(tx, "Stretch", grip.layout, stretched);
                Ok(())
            });
        }
        if !copy {
            return ed.transaction("Move", move |tx| {
                record_move(tx, &picked, dx, dy);
                Ok(())
            });
        }
        let copies: Vec<_> = objects
            .iter()
            .map(|o| (o.entity.translated(dx, dy), o.attrs.clone()))
            .collect();
        let sources = objects.iter().map(|o| o.id).collect();
        let frames = picked.frames.clone();
        ed.transaction("Copy", move |tx| {
            if !copies.is_empty() {
                tx.perform(AddCopies::new("Copy", copies).with_sources(sources));
            }
            if let Some(frames) = frames {
                frames.record_copy(tx, "Copy", dx, dy);
            }
            Ok(())
        })?;
    }
}
