//! The vertex edits of a polyline's grip: which vertex or segment the hot
//! grip is, and removing or straightening it at once.

use loricad_commands::{Cancelled, Editor};
use loricad_core::VertexGrip;
use loricad_ui::key;

use super::{single, Hot};

/// The polyline grip being edited, when it is one grip of one polyline.
pub(super) fn polyline_grip(hot: &[Hot]) -> Option<VertexGrip> {
    match hot {
        [h] => h.entity.vertex_grip(*single(h)?),
        _ => None,
    }
}

/// Remove the vertex of a grip, or straighten the arc of one, as one undo
/// step; the command is done.
pub(super) fn remove_or_straighten(ed: &Editor, hot: &[Hot]) -> Result<(), Cancelled> {
    let [h] = hot else { return Ok(()) };
    let made = match polyline_grip(hot) {
        Some(VertexGrip::Vertex(i)) => ("Remove Vertex", h.entity.with_vertex_removed(i)),
        Some(VertexGrip::Segment { index, .. }) => {
            ("Convert to Line", h.entity.with_segment_straight(index))
        }
        None => return Ok(()),
    };
    let (name, Some(entity)) = made else {
        ed.say(key!("The objects cannot be changed that way."));
        return Ok(());
    };
    let id = h.id;
    ed.transaction(name, move |tx| {
        tx.modify(id, move |_| entity);
        Ok(())
    })
}
