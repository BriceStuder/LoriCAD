//! A row of the Geometry section: a property's value, and the total under it.

use eframe::egui::{self, Align2, FontId, Sense, Ui};
use loricad_core::{Entity, Object, Units};
use loricad_ui::i18n::tr;
use loricad_ui::Theme;

use super::{flag_cell, row_frame, text_cell, Edit};
use crate::attr_rows;
use crate::object_group::Group;
use crate::properties::{self, Row};
use crate::state::AppState;
use crate::viewport_scale_list;

/// The lengths or areas of the shown entities added up, under `row`: read
/// only, since there is no one way to share a new total among them. Empty
/// when one of them cannot be measured.
pub(super) fn total_row(
    ui: &mut Ui,
    theme: &Theme,
    units: &Units,
    entities: &[&Entity],
    row: &Row,
) {
    let Some(label) = properties::total_label(row.field) else {
        return;
    };
    let (_, cell) = row_frame(ui, theme, &tr(label));
    let total = properties::total(entities, row.field);
    let shown = if total.is_finite() {
        properties::format(units, row.unit, total)
    } else {
        String::new()
    };
    ui.painter().text(
        cell.left_center() + egui::vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        shown,
        FontId::proportional(theme.font_size_body),
        theme.colors.text_weak,
    );
}

/// One property row, of the entities of `kind` (the panel's type filter).
/// Returns the edit when a value is committed (Enter
/// or clicking away); Esc discards it. Entities that disagree show "Varies"
/// and typing a value sets all of them. A yes-or-no row is a check box, and
/// a viewport's scale also has the ribbon's list of scales.
pub(super) fn value_row(
    ui: &mut Ui,
    theme: &Theme,
    state: &AppState,
    objects: &[&Object],
    row: &Row,
    kind: Option<Group>,
) -> Option<Edit> {
    let document = state.session().document();
    let changed = |value| Edit::Value {
        field: row.field,
        label: row.label,
        value,
        kind,
    };
    let per = properties::shown_per(document, document.active_layout(), row.unit);
    let shared = properties::shared_object_value(document, objects, row.field);
    let shown = shared
        .map(|v| properties::format(document.units(), row.unit, v / per))
        .unwrap_or_default();
    let label = tr(row.label);
    let (label_cell, cell) = row_frame(ui, theme, &label);
    ui.interact(
        label_cell,
        ui.scope_id().with(("label", row.field)),
        Sense::hover(),
    )
    .on_hover_text(match properties::unit_name(document, row.unit) {
        suffix if suffix.is_empty() => label.into_owned(),
        suffix => format!("{label} ({suffix})"),
    });
    if row.unit == properties::Unit::Flag {
        let id = ui.scope_id().with(("property_flag", row.field));
        let on = flag_cell(ui, theme, cell, id, shared.map(|v| v != 0.0), row.editable)?;
        return Some(changed(if on { 1.0 } else { 0.0 }));
    }
    if !row.editable {
        let varies = tr(attr_rows::VARIES);
        let text = if shared.is_some() {
            shown.as_str()
        } else {
            &varies
        };
        ui.painter().text(
            cell.left_center() + egui::vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(theme.font_size_body),
            theme.colors.text_weak,
        );
        return None;
    }

    let id = egui::Id::unique(("property", row.field));
    let mut field = cell;
    if row.unit == properties::Unit::Ratio {
        let picked = viewport_scale_list::cell_list(ui, theme, id.with("list"), cell, state);
        if picked.is_some() {
            return picked.map(Edit::ViewportScale);
        }
        field.max.x -= viewport_scale_list::ARROW_W;
    }
    let committed = text_cell(ui, theme, field, id, &shown)?;
    let typed = properties::parse(document.units(), row.unit, &committed)?;
    Some(changed(typed * per))
}
