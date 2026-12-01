//! The points a person would snap to in a picture (the ends, corners and
//! crossings of its line work), found off the main thread and kept beside
//! the drawing. They are not part of the drawing's history or file: they are
//! worked out again from the picture, and a copy of the drawing shares them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::{Point, RasterImageDefId};

/// Feature points by picture: its definition and the number naming its
/// clean-up steps (`ops_key`), since cleaning changes what is there.
type Found = HashMap<(RasterImageDefId, u64), Arc<Vec<Point>>>;

#[derive(Clone, Debug, Default)]
pub struct RasterFeatures {
    found: Arc<Mutex<Found>>,
}

/// Always equal: what is remembered here takes no part in what the drawing is.
impl PartialEq for RasterFeatures {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl RasterFeatures {
    /// The points of a picture, in its own pixels (up from the lower left
    /// corner), if they have been found.
    pub fn get(&self, def: RasterImageDefId, ops: u64) -> Option<Arc<Vec<Point>>> {
        self.found.lock().ok()?.get(&(def, ops)).cloned()
    }

    pub fn insert(&self, def: RasterImageDefId, ops: u64, points: Vec<Point>) {
        if let Ok(mut found) = self.found.lock() {
            found.insert((def, ops), Arc::new(points));
        }
    }

    /// Forget the points of a definition (its file changed or went).
    pub fn forget(&self, def: RasterImageDefId) {
        if let Ok(mut found) = self.found.lock() {
            found.retain(|(d, _), _| *d != def);
        }
    }

    /// Whether anything is remembered for the picture.
    pub fn has(&self, def: RasterImageDefId, ops: u64) -> bool {
        self.get(def, ops).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_kept_by_picture_and_shared_by_a_copy_and_never_make_drawings_differ() {
        let a = RasterFeatures::default();
        let id = RasterImageDefId(1);
        assert!(!a.has(id, 0));
        a.insert(id, 0, vec![Point::new(1.0, 2.0)]);
        assert_eq!(a.get(id, 0).unwrap().len(), 1);
        assert!(a.get(id, 7).is_none(), "other steps, other points");
        let b = a.clone();
        b.insert(id, 7, vec![]);
        assert!(a.has(id, 7), "a copy shares what is found");
        assert_eq!(a, RasterFeatures::default());
        a.forget(id);
        assert!(!b.has(id, 0) && !b.has(id, 7));
    }
}
