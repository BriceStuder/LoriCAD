//! Pictures going from one drawing to another. The copied drawing takes the
//! definitions its pictures name and no others; the target shares the one it
//! has for the same file, or gets a copy under a new id. The core compares
//! the saved paths as they are spelled: the caller writes them for the
//! target's folder first (`loricad_files::CarriedPaths`).

use std::collections::HashSet;

use super::{Absorbed, Merge};
use crate::{Document, ImageEntity, PathMove, RasterImageDef, RasterImageDefId};

/// The definition table and its id counter at one moment.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RasterTable {
    defs: Vec<RasterImageDef>,
    next: u64,
}

/// The table before and after pictures brought definitions in.
#[derive(Clone, Debug)]
pub(super) struct RasterChange {
    before: RasterTable,
    after: RasterTable,
}

impl RasterChange {
    /// What changed since `before`, if anything did.
    pub(super) fn since(before: RasterTable, document: &Document) -> Option<Self> {
        let after = document.raster_table();
        (before != after).then_some(Self { before, after })
    }

    pub(super) fn undo(&self, document: &mut Document) {
        document.replace_raster_defs(self.before.defs.clone(), self.before.next);
    }

    pub(super) fn redo(&self, document: &mut Document) {
        document.replace_raster_defs(self.after.defs.clone(), self.after.next);
    }
}

impl Absorbed {
    /// Whether it added image definitions.
    pub fn has_rasters(&self) -> bool {
        self.rasters.is_some()
    }

    /// The drawing was saved in another folder: pass every saved path that
    /// undo and redo bring back through `moved`.
    pub fn move_reference_paths(&mut self, moved: &PathMove) {
        if let Some(change) = &mut self.rasters {
            for table in [&mut change.before, &mut change.after] {
                table.defs.iter_mut().for_each(|def| def.move_path(moved));
            }
        }
    }
}

impl Document {
    pub(super) fn raster_table(&self) -> RasterTable {
        RasterTable {
            defs: self.raster_defs().to_vec(),
            next: self.next_raster_def_id(),
        }
    }

    /// Take from `source` the definitions this drawing's pictures name, under
    /// the same ids.
    pub(super) fn take_raster_defs(&mut self, source: &Document) {
        let used: HashSet<RasterImageDefId> = self.raster_use_counts().into_keys().collect();
        for def in source.raster_defs().iter().filter(|d| used.contains(&d.id)) {
            self.push_raster_def(def.clone());
        }
    }
}

impl Merge<'_> {
    /// `image` naming the target's definition of the same file.
    pub(super) fn image(&mut self, image: &ImageEntity) -> ImageEntity {
        let mut image = image.clone();
        // A valid drawing has a definition for each of its pictures.
        let Some(def) = self.src.raster_def(image.def) else {
            return image;
        };
        // A definition of another size is of the file before it changed: the
        // picture is placed by its pixels, so it cannot use it.
        let shared =
            self.dst.raster_defs().iter().find(|d| {
                d.path == def.path && (d.size_px == image.size_px || d.size_px == (0, 0))
            });
        image.def = match shared {
            Some(same) => same.id,
            None => {
                let mut copy = def.clone();
                copy.id = self.dst.allocate_raster_def_id();
                copy.name = self.dst.unique_raster_name(&def.name);
                let id = copy.id;
                self.dst.push_raster_def(copy);
                id
            }
        };
        image
    }
}

#[cfg(test)]
mod tests {
    use super::super::Placement;
    use super::*;
    use crate::{Entity, EntityId, Point, RasterResolutionUnits};

    const HERE: Placement = Placement::Loose { dx: 5.0, dy: 0.0 };

    fn define(doc: &mut Document, name: &str, path: &str, size: (u32, u32)) -> RasterImageDefId {
        let id = doc.allocate_raster_def_id();
        doc.push_raster_def(RasterImageDef {
            id,
            name: name.to_owned(),
            path: path.to_owned(),
            size_px: size,
            pixel_size: (1.0, 1.0),
            loaded: true,
            resolution_units: RasterResolutionUnits::None,
        });
        id
    }

    fn place(doc: &mut Document, def: RasterImageDefId, size: (u32, u32)) -> EntityId {
        let (at, u, v) = (
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(0.0, 1.0),
        );
        let image = ImageEntity::new(def, at, u, v, size).unwrap();
        doc.add(Entity::Image(Box::new(image)))
    }

    fn def_of(doc: &Document, id: EntityId) -> &RasterImageDef {
        let Some(Entity::Image(image)) = doc.get(id) else {
            panic!("not a picture");
        };
        doc.raster_def(image.def).unwrap()
    }

    #[test]
    fn a_picture_brings_its_definition_under_a_new_id_and_undo_and_redo_are_exact() {
        let mut src = Document::default();
        define(&mut src, "other", "other.png", (3, 3));
        let logo = define(&mut src, "logo", "logo.png", (10, 20));
        let id = place(&mut src, logo, (10, 20));
        let copied = src.extract(&[id]);
        assert_eq!(copied.raster_defs().len(), 1, "only the one it shows");
        assert_eq!(copied.validate(), Ok(()));

        let mut dst = Document::default();
        define(&mut dst, "logo", "else.png", (3, 3));
        define(&mut dst, "plan", "plan.png", (3, 3));
        let before = dst.clone();
        let mut done = dst.absorb(&copied, &HERE, None);
        assert!(done.has_rasters());
        let def = def_of(&dst, done.ids()[0]);
        assert_eq!(
            (def.name.as_str(), def.path.as_str()),
            ("logo 1", "logo.png")
        );
        assert_eq!(dst.validate(), Ok(()));

        let after = dst.clone();
        dst.unabsorb(&done);
        assert_eq!(dst.raster_defs(), before.raster_defs());
        assert_eq!(dst.validate(), Ok(()));
        dst.reabsorb(&done);
        assert_eq!(dst, after);

        done.move_reference_paths(&|p| Some(format!("../{p}")));
        dst.unabsorb(&done);
        assert_eq!(dst.raster_defs()[0].path, "../else.png");
        dst.reabsorb(&done);
        assert_eq!(def_of(&dst, done.ids()[0]).path, "../logo.png");
    }

    #[test]
    fn the_same_file_is_shared_unless_its_size_differs() {
        let mut doc = Document::default();
        let logo = define(&mut doc, "logo", "logo.png", (10, 20));
        let ids = [
            place(&mut doc, logo, (10, 20)),
            place(&mut doc, logo, (10, 20)),
        ];
        let copied = doc.extract(&ids);
        let done = doc.absorb(&copied, &HERE, None);
        assert!(!done.has_rasters());
        assert_eq!(doc.raster_uses(logo), 4);

        let mut older = Document::default();
        define(&mut older, "logo", "logo.png", (5, 5));
        let done = older.absorb(&copied, &HERE, None);
        assert_eq!(older.raster_defs().len(), 2, "one more for both pictures");
        assert_eq!(def_of(&older, done.ids()[1]).size_px, (10, 20));
        assert_eq!(older.validate(), Ok(()));
    }
}
