//! Viewports of a sheet: the view each one shows, the layers hidden in it
//! and the outline it takes.

use std::collections::HashMap;
use std::f64::consts::TAU;

use loricad_core::layout::clip::closed_outline;
use loricad_core::{Ccs, Document, Entity, EntityId, LayerId, Viewport};
use loricad_dwg::{DwgEntity, DwgHandle, DwgViewport, Shape};

use super::super::warnings::Notes;
use super::{point, Refused};
use crate::layout_import;

/// The viewport, still rectangular: [`Outlines`] clips it once the sheet's
/// other objects are there. Only a view straight down on the model is shown.
pub(super) fn entity(
    v: &DwgViewport,
    layers: &HashMap<DwgHandle, LayerId>,
    notes: &mut Notes,
) -> Result<Entity, Refused> {
    let [x, y, z] = v.direction;
    if v.perspective || x.abs() >= 1e-9 || y.abs() >= 1e-9 || z <= 0.0 {
        return Err(Refused::View);
    }
    let twist = v.twist.rem_euclid(TAU);
    let ccs = match v.ucs {
        Some([origin, x, y]) => Ccs::from_axes(origin, x, y).unwrap_or_else(|| {
            notes.tilted_ccs += 1;
            Ccs::WORLD
        }),
        None => Ccs::WORLD,
    };
    let target = point([v.target[0], v.target[1]]);
    Ok(Entity::Viewport(Box::new(Viewport {
        center: point(v.center),
        width: v.width,
        height: v.height,
        view_center: layout_import::view_center(target, point(v.view_center), twist),
        scale: v.height / v.view_height,
        locked: v.locked,
        on: v.on,
        frozen: frozen(&v.frozen, layers),
        ccs,
        twist,
        clip: None,
        given_scale: None,
    })))
}

/// The document's layers for the file's, sorted and each once.
pub(super) fn frozen(handles: &[DwgHandle], layers: &HashMap<DwgHandle, LayerId>) -> Vec<LayerId> {
    let mut frozen: Vec<LayerId> = handles
        .iter()
        .filter_map(|h| layers.get(h))
        .copied()
        .collect();
    frozen.sort_unstable();
    frozen.dedup();
    frozen
}

/// The viewports of a sheet that take the outline of another object, which
/// may come after them.
pub(super) struct Outlines {
    /// The viewport and the object, by their handles.
    pairs: Vec<(DwgHandle, DwgHandle)>,
    placed: HashMap<DwgHandle, Option<EntityId>>,
}

impl Outlines {
    pub fn of(entities: &[DwgEntity]) -> Self {
        let outline = |e: &DwgEntity| match &e.shape {
            Shape::Viewport(v) => Some((e.handle, v.outline?)),
            _ => None,
        };
        let pairs: Vec<_> = entities.iter().filter_map(outline).collect();
        let placed = pairs.iter().flat_map(|&(v, o)| [(v, None), (o, None)]);
        Outlines {
            placed: placed.collect(),
            pairs,
        }
    }

    /// Notes the object an entity became.
    pub fn insert(&mut self, handle: DwgHandle, id: EntityId) {
        if let Some(placed) = self.placed.get_mut(&handle) {
            *placed = Some(id);
        }
    }

    /// Gives each viewport its outline. One whose object is not there, or is
    /// not closed, stays rectangular and is counted.
    pub fn clip(self, document: &mut Document, notes: &mut Notes) {
        let id_of = |handle| self.placed.get(handle).copied().flatten();
        for (viewport, outline) in &self.pairs {
            let Some(id) = id_of(viewport) else {
                continue;
            };
            let Some(mut clipped) = document.viewport(id).cloned() else {
                continue;
            };
            let closed = |id: &EntityId| {
                let object = document.object(*id);
                object.is_some_and(|o| closed_outline(&o.entity, 0.01).is_some())
            };
            clipped.clip = id_of(outline).filter(closed);
            if clipped.clip.is_some() {
                document.replace(id, Entity::Viewport(Box::new(clipped)));
            } else {
                notes.unclipped += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use loricad_core::{Attributes, Point};

    const LAYER: DwgHandle = DwgHandle(0x10);

    fn window() -> DwgViewport {
        DwgViewport {
            center: [100.0, 50.0],
            width: 80.0,
            height: 40.0,
            direction: [0.0, 0.0, 1.0],
            view_center: [0.0, 1000.0],
            view_height: 2000.0,
            on: true,
            ..DwgViewport::default()
        }
    }

    fn layers() -> HashMap<DwgHandle, LayerId> {
        HashMap::from([(LAYER, LayerId::DEFAULT)])
    }

    fn converted(v: &DwgViewport, notes: &mut Notes) -> Option<Viewport> {
        match entity(v, &layers(), notes) {
            Ok(Entity::Viewport(v)) => Some(*v),
            _ => None,
        }
    }

    #[test]
    fn a_turned_view_is_centred_from_its_target_along_its_own_axes() {
        let v = DwgViewport {
            target: [5.0, 6.0, 0.0],
            twist: std::f64::consts::FRAC_PI_2,
            frozen: vec![LAYER, DwgHandle(0x99), LAYER],
            ..window()
        };
        let vp = converted(&v, &mut Notes::default()).unwrap();
        // Up on the sheet is to the right in a model turned a quarter left.
        let c = vp.view_center;
        assert!((c.x - 1005.0).abs() < 1e-9 && (c.y - 6.0).abs() < 1e-9);
        assert_eq!((vp.scale, vp.on), (0.02, true));
        assert_eq!(vp.frozen, [LayerId::DEFAULT]);
    }

    #[test]
    fn a_perspective_or_3d_view_is_refused() {
        let mut notes = Notes::default();
        let tilted = DwgViewport {
            direction: [1.0, 0.0, 1.0],
            ..window()
        };
        let perspective = DwgViewport {
            perspective: true,
            ..window()
        };
        assert!(converted(&tilted, &mut notes).is_none());
        assert!(converted(&perspective, &mut notes).is_none());
    }

    #[test]
    fn a_tilted_coordinate_system_is_read_as_world_and_counted() {
        let mut notes = Notes::default();
        let v = DwgViewport {
            ucs: Some([[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]),
            ..window()
        };
        assert_eq!(converted(&v, &mut notes).unwrap().ccs, Ccs::WORLD);
        assert_eq!(notes.tilted_ccs, 1);
    }

    /// A sheet's viewport that takes the outline of `outline`, placed after it.
    fn clipped(outline: Entity) -> (Option<EntityId>, usize) {
        let mut document = Document::default();
        let (layout, _) = document.new_layout("Sheet", 420.0, 297.0);
        let sheet = layout.id;
        document.set_layouts(vec![layout]);
        document.set_active_layout(Some(sheet));
        let mut notes = Notes::default();
        let (window, circle) = (DwgHandle(1), DwgHandle(2));
        let viewport = converted(&self::window(), &mut notes).unwrap();
        let mut outlines = Outlines {
            pairs: vec![(window, circle)],
            placed: HashMap::from([(window, None), (circle, None)]),
        };
        let mut add = |entity| document.add_with(entity, Attributes::on_layer(LayerId::DEFAULT));
        let id = add(Entity::Viewport(Box::new(viewport)));
        outlines.insert(window, id);
        outlines.insert(circle, add(outline));
        outlines.clip(&mut document, &mut notes);
        (document.viewport(id).unwrap().clip, notes.unclipped)
    }

    #[test]
    fn a_viewport_takes_a_closed_outline_and_stays_rectangular_without() {
        let center = Point::new(100.0, 50.0);
        let circle = Entity::Circle {
            center,
            radius: 20.0,
        };
        assert!(matches!(clipped(circle), (Some(_), 0)));
        let open = Entity::Line {
            start: center,
            end: Point::new(0.0, 0.0),
        };
        assert_eq!(clipped(open), (None, 1));
    }
}
