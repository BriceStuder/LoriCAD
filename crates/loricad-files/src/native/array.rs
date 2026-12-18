//! Associative arrays: the records beside the objects (see
//! `loricad_core::array_record`). Left out of the file when there are none.
//! The objects a record names are the file's own objects; a name that is not
//! one of them (an item erased since) is dropped on reading, and a record left
//! with no source is dropped.

use std::collections::HashSet;

use loricad_core::array::Placement;
use loricad_core::{ArrayRecord, ArrayShape, Document, EntityId, ItemChange, ItemOverride, Point};
use serde::{Deserialize, Serialize};

use super::ccs::CcsDto;
use super::entity::invalid;
use super::limits;
use crate::FileError;

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ShapeDto {
    Rectangular {
        columns: usize,
        rows: usize,
        column_spacing: f64,
        row_spacing: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ccs: Option<CcsDto>,
    },
    Polar {
        center: [f64; 2],
        items: usize,
        fill: f64,
        rotate: bool,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        rows: usize,
        #[serde(default, skip_serializing_if = "is_zero")]
        row_spacing: f64,
    },
    Path {
        path: u64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reversed: bool,
        items: usize,
        spacing: f64,
        align: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        divide: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fill_path: bool,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        rows: usize,
        #[serde(default, skip_serializing_if = "is_zero")]
        row_spacing: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tangent: Option<f64>,
    },
}

fn one() -> usize {
    1
}

fn is_one(n: &usize) -> bool {
    *n == 1
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

/// An item changed by hand.
#[derive(Serialize, Deserialize)]
struct OverrideDto {
    index: usize,
    /// Absent when the item was erased, else where it sits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    placed: Option<PlacementDto>,
}

#[derive(Serialize, Deserialize)]
struct PlacementDto {
    offset: [f64; 2],
    pivot: [f64; 2],
    angle: f64,
}

impl OverrideDto {
    fn of(o: &ItemOverride) -> Self {
        Self {
            index: o.index,
            placed: match o.change {
                ItemChange::Erased => None,
                ItemChange::Placed(p) => Some(PlacementDto {
                    offset: [p.offset.x, p.offset.y],
                    pivot: [p.pivot.x, p.pivot.y],
                    angle: p.angle,
                }),
            },
        }
    }

    fn read(self) -> ItemOverride {
        ItemOverride {
            index: self.index,
            change: match self.placed {
                None => ItemChange::Erased,
                Some(p) => ItemChange::Placed(Placement {
                    offset: Point::new(p.offset[0], p.offset[1]),
                    pivot: Point::new(p.pivot[0], p.pivot[1]),
                    angle: p.angle,
                }),
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
struct ArrayDto {
    id: u64,
    #[serde(deserialize_with = "limits::objects")]
    sources: Vec<u64>,
    #[serde(deserialize_with = "limits::objects")]
    items: Vec<u64>,
    shape: ShapeDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<[f64; 2]>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "limits::objects"
    )]
    overrides: Vec<OverrideDto>,
}

/// The document's own field.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct TableDto {
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "limits::table_rows"
    )]
    arrays: Vec<ArrayDto>,
}

impl TableDto {
    pub(super) fn of(document: &Document) -> Self {
        let ids = |ids: &[EntityId]| ids.iter().map(|id| id.0).collect();
        Self {
            arrays: document
                .arrays()
                .iter()
                .map(|a| ArrayDto {
                    id: a.id,
                    sources: ids(&a.sources),
                    items: ids(&a.items),
                    shape: match a.shape {
                        ArrayShape::Rectangular {
                            columns,
                            rows,
                            column_spacing,
                            row_spacing,
                            ccs,
                        } => ShapeDto::Rectangular {
                            columns,
                            rows,
                            column_spacing,
                            row_spacing,
                            ccs: CcsDto::unless_world(ccs),
                        },
                        ArrayShape::Polar {
                            center,
                            items,
                            fill,
                            rotate,
                            rows,
                            row_spacing,
                        } => ShapeDto::Polar {
                            center: [center.x, center.y],
                            items,
                            fill,
                            rotate,
                            rows,
                            row_spacing,
                        },
                        ArrayShape::Path {
                            path,
                            reversed,
                            items,
                            spacing,
                            align,
                            divide,
                            fill_path,
                            rows,
                            row_spacing,
                            tangent,
                        } => ShapeDto::Path {
                            path: path.0,
                            reversed,
                            items,
                            spacing,
                            align,
                            divide,
                            fill_path,
                            rows,
                            row_spacing,
                            tangent,
                        },
                    },
                    base: a.base.map(|b| [b.x, b.y]),
                    overrides: a.overrides.iter().map(OverrideDto::of).collect(),
                })
                .collect(),
        }
    }

    /// Install the records once the objects are in `document`: `known` are the
    /// ids of the file's objects.
    pub(super) fn load(
        self,
        document: &mut Document,
        known: &HashSet<u64>,
    ) -> Result<(), FileError> {
        let mut records = Vec::new();
        let mut seen = HashSet::new();
        for dto in self.arrays {
            if !seen.insert(dto.id) {
                return invalid(format!("array {} appears twice", dto.id));
            }
            let alive = |ids: Vec<u64>| -> Vec<EntityId> {
                ids.into_iter()
                    .filter(|id| known.contains(id))
                    .map(EntityId)
                    .collect()
            };
            let (sources, items) = (alive(dto.sources), alive(dto.items));
            if sources.is_empty() {
                continue;
            }
            let shape = match dto.shape {
                ShapeDto::Rectangular {
                    columns,
                    rows,
                    column_spacing,
                    row_spacing,
                    ccs,
                } => ArrayShape::Rectangular {
                    columns,
                    rows,
                    column_spacing,
                    row_spacing,
                    ccs: ccs.map(CcsDto::read).transpose()?.unwrap_or_default(),
                },
                ShapeDto::Polar {
                    center,
                    items,
                    fill,
                    rotate,
                    rows,
                    row_spacing,
                } => ArrayShape::Polar {
                    center: Point::new(center[0], center[1]),
                    items,
                    fill,
                    rotate,
                    rows,
                    row_spacing,
                },
                ShapeDto::Path {
                    path,
                    reversed,
                    items,
                    spacing,
                    align,
                    divide,
                    fill_path,
                    rows,
                    row_spacing,
                    tangent,
                } => ArrayShape::Path {
                    path: EntityId(path),
                    reversed,
                    items,
                    spacing,
                    align,
                    divide,
                    fill_path,
                    rows,
                    row_spacing,
                    tangent,
                },
            };
            if !shape_is_sane(&shape) {
                return invalid(format!("array {} has settings that cannot be used", dto.id));
            }
            records.push(ArrayRecord {
                id: dto.id,
                sources,
                items,
                shape,
                base: dto.base.map(|b| Point::new(b[0], b[1])),
                overrides: dto.overrides.into_iter().map(OverrideDto::read).collect(),
            });
        }
        document.set_arrays(records);
        Ok(())
    }
}

/// Counts that can be laid out and numbers that are numbers.
fn shape_is_sane(shape: &ArrayShape) -> bool {
    let count = |n: usize| (1..=loricad_core::array::MAX_ITEMS).contains(&n);
    match *shape {
        ArrayShape::Rectangular {
            columns,
            rows,
            column_spacing,
            row_spacing,
            ..
        } => count(columns) && count(rows) && column_spacing.is_finite() && row_spacing.is_finite(),
        ArrayShape::Polar {
            center,
            items,
            fill,
            rows,
            row_spacing,
            ..
        } => {
            count(items)
                && count(rows)
                && count(items.saturating_mul(rows))
                && [fill, center.x, center.y, row_spacing]
                    .iter()
                    .all(|n| n.is_finite())
        }
        ArrayShape::Path {
            items,
            spacing,
            rows,
            row_spacing,
            ..
        } => {
            count(items)
                && count(rows)
                && count(items.saturating_mul(rows))
                && spacing.is_finite()
                && row_spacing.is_finite()
        }
    }
}

#[cfg(test)]
mod tests {
    use loricad_core::{Attributes, Entity, LayerId, Object};

    use super::*;
    use crate::native::tests::roundtrip;
    use crate::native::NativeFormat;
    use crate::FileFormat;

    fn with_objects(count: u64) -> Document {
        let mut document = Document::default();
        for i in 1..=count {
            document.push(Object::new(
                EntityId(i),
                Entity::Point {
                    at: Point::new(i as f64, 0.0),
                },
                Attributes::on_layer(LayerId::DEFAULT),
                None,
            ));
        }
        document.reserve_ids(count + 1, 1);
        document
    }

    fn polar() -> ArrayRecord {
        ArrayRecord {
            id: 3,
            sources: vec![EntityId(1)],
            items: vec![EntityId(2), EntityId(3)],
            shape: ArrayShape::Polar {
                center: Point::new(5.0, -1.0),
                items: 3,
                fill: 2.5,
                rotate: false,
                rows: 2,
                row_spacing: 1.5,
            },
            base: Some(Point::new(6.0, 0.5)),
            overrides: vec![
                ItemOverride {
                    index: 2,
                    change: ItemChange::Erased,
                },
                ItemOverride {
                    index: 4,
                    change: ItemChange::Placed(Placement {
                        offset: Point::new(1.0, 2.0),
                        pivot: Point::new(0.5, 0.5),
                        angle: 0.25,
                    }),
                },
            ],
        }
    }

    #[test]
    fn no_arrays_leave_no_trace_in_the_file() {
        let text =
            String::from_utf8(NativeFormat.write(&Document::default()).unwrap().bytes).unwrap();
        assert!(!text.contains("arrays"));
    }

    #[test]
    fn every_kind_of_array_round_trips() {
        let mut document = with_objects(8);
        let rect = ArrayRecord {
            id: 1,
            sources: vec![EntityId(4)],
            items: vec![EntityId(5)],
            shape: ArrayShape::Rectangular {
                columns: 2,
                rows: 1,
                column_spacing: 3.5,
                row_spacing: -2.0,
                ccs: loricad_core::Ccs::new(Point::new(1.0, 2.0), 0.5),
            },
            base: None,
            overrides: Vec::new(),
        };
        let path = ArrayRecord {
            id: 4,
            sources: vec![EntityId(6)],
            items: vec![EntityId(7)],
            shape: ArrayShape::Path {
                path: EntityId(8),
                reversed: true,
                items: 2,
                spacing: 4.0,
                align: true,
                divide: true,
                fill_path: true,
                rows: 3,
                row_spacing: -1.0,
                tangent: Some(0.5),
            },
            base: None,
            overrides: Vec::new(),
        };
        document.set_arrays(vec![rect, polar(), path]);
        let loaded = roundtrip(&document);
        assert_eq!(loaded.arrays(), document.arrays());
    }

    #[test]
    fn an_array_written_before_rows_and_overrides_still_reads() {
        let old = r#"{"id":1,"sources":[1],"items":[2],
            "shape":{"kind":"polar","center":[0.0,0.0],"items":3,"fill":1.0,"rotate":true}}"#;
        let dto: ArrayDto = serde_json::from_str(old).unwrap();
        let mut document = with_objects(2);
        TableDto { arrays: vec![dto] }
            .load(&mut document, &[1, 2].into_iter().collect())
            .unwrap();
        let record = &document.arrays()[0];
        assert_eq!(
            record.shape,
            ArrayShape::polar(Point::new(0.0, 0.0), 3, 1.0, true)
        );
        assert!(record.base.is_none() && record.overrides.is_empty());
    }

    #[test]
    fn items_that_are_gone_are_dropped_and_so_is_an_array_with_no_source() {
        let mut document = with_objects(3);
        let mut lost = polar();
        lost.items.push(EntityId(99));
        let orphan = ArrayRecord {
            id: 9,
            sources: vec![EntityId(98)],
            ..polar()
        };
        document.set_arrays(vec![lost, orphan]);
        let loaded = roundtrip(&document);
        assert_eq!(loaded.arrays().len(), 1);
        assert_eq!(loaded.arrays()[0].items, [EntityId(2), EntityId(3)]);
    }
}
