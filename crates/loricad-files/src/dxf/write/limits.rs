//! What R12 cannot hold. Something drawn that it has no place for stops the
//! export, so nothing disappears from the drawing without the user knowing;
//! what only changes how the drawing is set up is left out, and said.

use std::collections::{BTreeMap, HashSet};

use loricad_core::{Document, Entity, EntityKind, InsertUnits, Layer, LayoutId};

/// Something drawn that R12 cannot hold (or that its writer does not write).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum R12Refusal {
    /// Objects of this kind in model space. Multiline and single-line text
    /// are both `Text`.
    Objects(EntityKind),
    /// Layouts with something drawn on the sheet besides viewports.
    Layouts,
}

/// What stops `document` from being written as R12, with how many there are
/// of each. Empty when it can be written.
pub fn r12_refusals(document: &Document) -> Vec<(R12Refusal, usize)> {
    let mut found = BTreeMap::new();
    for object in document.model_objects() {
        let kind = match object.entity.kind() {
            EntityKind::Arc
            | EntityKind::Circle
            | EntityKind::Line
            | EntityKind::Point
            | EntityKind::Polyline
            | EntityKind::Rectangle => continue,
            EntityKind::MText => EntityKind::Text,
            other => other,
        };
        *found.entry(R12Refusal::Objects(kind)).or_insert(0) += 1;
    }
    let drawn = drawn_layouts(document);
    if drawn > 0 {
        found.insert(R12Refusal::Layouts, drawn);
    }
    found.into_iter().collect()
}

/// The layouts with something on their sheet besides viewports. The others
/// cannot stop an export: AutoCAD puts a layout in every drawing.
fn drawn_layouts(document: &Document) -> usize {
    let objects = document.objects().iter();
    let drawn: HashSet<LayoutId> = objects
        .filter(|o| !matches!(o.entity, Entity::Viewport(_)))
        .filter_map(|o| o.layout)
        .collect();
    drawn.len()
}

/// What an R12 file leaves out of a drawing it can hold, besides the colours
/// and lineweights its writer meets on the way. `renamed` is how many names
/// had to change.
pub(super) fn notes(document: &Document, renamed: usize) -> Vec<String> {
    let mut notes = Vec::new();
    if renamed > 0 {
        notes.push(format!(
            "{} of layers, linetypes or coordinate systems changed: DXF R12 allows only 31 letters, digits, $, - and _.",
            loricad_core::plural(renamed, "name")
        ));
    }
    if document.units().insert != InsertUnits::UNITLESS {
        notes.push(
            "The insertion units are not part of this DXF version and were left out.".to_owned(),
        );
    }
    if document.model_plot() != &loricad_core::PlotSettings::for_model() {
        notes.push(
            "The Model tab's plot settings are not part of this DXF version and were left out."
                .to_owned(),
        );
    }
    if document.model_twist() != 0.0 {
        notes.push("The turned view of the Model tab was left out.".to_owned());
    }
    let layers = |test: fn(&Layer) -> bool| document.layers().iter().filter(|l| test(l)).count();
    for (count, what) in [
        (document.layouts().len(), "empty layout"),
        (document.blocks().len(), "unused block"),
        (document.groups().len(), "group"),
        (layers(Layer::no_plot), "No Plot layer setting"),
        (layers(|l| l.frozen_in_model), "Model tab layer freeze"),
    ] {
        if count > 0 {
            notes.push(format!(
                "{} {} left out of the DXF R12 file.",
                loricad_core::plural(count, what),
                if count == 1 { "was" } else { "were" }
            ));
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use loricad_core::{Attributes, Ellipse, MText, Point, TextStyleId};

    use super::super::write_r12;
    use super::*;

    fn line() -> Entity {
        Entity::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 0.0),
        }
    }

    fn text() -> Entity {
        let at = Point::new(0.0, 0.0);
        Entity::MText(Box::new(MText::new(at, 2.5, "x", TextStyleId::STANDARD)))
    }

    #[test]
    fn what_is_drawn_and_has_no_place_in_r12_is_counted_and_refused() {
        let mut document = Document::default();
        document.add(line());
        assert!(r12_refusals(&document).is_empty());
        assert!(write_r12(&document).is_ok());
        document.add(text());
        document.add(text());
        let ellipse = Ellipse::full(Point::new(0.0, 0.0), Point::new(3.0, 0.0), 0.5).unwrap();
        document.add(Entity::Ellipse(ellipse));
        assert_eq!(
            r12_refusals(&document),
            [
                (R12Refusal::Objects(EntityKind::Ellipse), 1),
                (R12Refusal::Objects(EntityKind::Text), 2),
            ]
        );
        assert!(write_r12(&document).is_err());
    }

    #[test]
    fn a_layout_stops_the_export_only_when_something_is_drawn_on_it() {
        let mut document = Document::default();
        document.add(line());
        let (layout, viewport) = document.new_layout("Layout1", 420.0, 297.0);
        let id = layout.id;
        document.set_layouts(vec![layout]);
        document.push_viewport(id, viewport);
        assert!(r12_refusals(&document).is_empty());
        let notes = write_r12(&document).unwrap().notes;
        assert!(notes.iter().any(|n| n.starts_with("1 empty layout was")));
        document.set_active_layout(Some(id));
        document.add(line());
        assert_eq!(r12_refusals(&document), [(R12Refusal::Layouts, 1)]);
    }

    #[test]
    fn layer_settings_r12_has_no_place_for_are_said_to_be_left_out() {
        let mut document = Document::default();
        let id = document.allocate_layer_id();
        document.push_layer(Layer {
            plot: false,
            frozen_in_model: true,
            ..Layer::new(id, "Guides")
        });
        document.add_with(line(), Attributes::on_layer(id));
        let notes = write_r12(&document).unwrap().notes.join(" ");
        for what in ["No Plot layer setting", "Model tab layer freeze"] {
            assert!(notes.contains(&format!("1 {what} was left out")), "{notes}");
        }
    }
}
