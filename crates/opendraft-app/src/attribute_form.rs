//! The attribute values form: what a block's attributes will hold, typed
//! while it is inserted. A preview of the block as it is placed sits at the
//! top, with the value being typed in the accent colour; below it one row per
//! asked attribute (its prompt, with the tag on hover, and an eye-off icon
//! for an invisible one), and the preset and constant ones folded under
//! "Others" (constant ones shown, not edited). It is a piece on its own, not
//! a window: the insert dialog (`app/attribute_values_dialog.rs`) holds one,
//! and the Blocks palette can embed one the same way.

use eframe::egui;
use opendraft_core::block::values_draft::ValuesDraft;
use opendraft_core::block::Insert;
use opendraft_core::{Attributes, Document, Entity, EntityId, LayerId, Object, Point};
use opendraft_ui::{icons, Theme};
use rust_i18n::t;

/// How tall the rows' list may grow before it scrolls.
const LIST_HEIGHT: f32 = 260.0;
/// The width of the prompts' column.
const LABEL_WIDTH: f32 = 150.0;
/// The preview is never taller than this.
const PREVIEW_HEIGHT: f32 = 200.0;

/// The form and what it keeps between frames.
pub struct Form {
    pub draft: ValuesDraft,
    /// The row whose field has (or last had) the keyboard: drawn in the
    /// accent colour in the preview.
    focus: Option<usize>,
    /// The first asked field takes the keyboard on the first frame.
    focus_first: bool,
    preview: Preview,
}

/// What happened in the form this frame.
#[derive(Default)]
pub struct Shown {
    /// Enter was pressed in a field: the form is filled in.
    pub submitted: bool,
}

impl Form {
    pub fn new(draft: ValuesDraft) -> Self {
        let focus = draft.rows.iter().position(|r| r.asked());
        Self {
            draft,
            focus,
            focus_first: true,
            preview: Preview::default(),
        }
    }

    /// Draw the form in `ui`, `document` lending its layers and text styles
    /// to the preview.
    pub fn show(&mut self, ui: &mut egui::Ui, theme: &Theme, document: &Document) -> Shown {
        let mut shown = Shown::default();
        self.preview
            .show(ui, theme, document, &self.draft, self.focus);
        ui.add_space(8.0);
        let asked: Vec<usize> = (0..self.draft.rows.len())
            .filter(|i| self.draft.rows[*i].asked())
            .collect();
        let others: Vec<usize> = (0..self.draft.rows.len())
            .filter(|i| !self.draft.rows[*i].asked())
            .collect();
        egui::ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                self.rows(ui, theme, "attribute_values_asked", &asked, &mut shown);
                if !others.is_empty() {
                    ui.add_space(4.0);
                    egui::CollapsingHeader::new(t!("Others"))
                        .id_salt("attribute_values_others")
                        .default_open(false)
                        .show(ui, |ui| {
                            self.rows(ui, theme, "attribute_values_others", &others, &mut shown);
                        });
                }
            });
        shown
    }

    /// The rows `which`, as a grid: prompt, invisible mark, value.
    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        id: &str,
        which: &[usize],
        shown: &mut Shown,
    ) {
        egui::Grid::new(id)
            .num_columns(3)
            .spacing([6.0, 4.0])
            .show(ui, |ui| {
                for &i in which {
                    self.row(ui, theme, i, shown);
                    ui.end_row();
                }
            });
    }

    fn row(&mut self, ui: &mut egui::Ui, theme: &Theme, i: usize, shown: &mut Shown) {
        let row = &mut self.draft.rows[i];
        let tag = t!("Tag: %{tag}", tag = row.tag);
        ui.add_sized(
            [LABEL_WIDTH, 20.0],
            egui::Label::new(row.prompt.as_str()).truncate(),
        )
        .on_hover_text(tag.as_ref());
        if row.invisible {
            ui.add(
                opendraft_ui::icon_set::Icon::new(icons::BLOCK_ATTRIBUTE_INVISIBLE, 14.0)
                    .color(theme.colors.text_weak),
            )
            .on_hover_text(t!("Invisible: not shown in the drawing"));
        } else {
            // An empty cell as wide as the icon (`add_space` is refused in a
            // grid).
            ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
        }
        let field = egui::TextEdit::singleline(&mut row.text)
            .desired_width(ui.available_width().max(120.0));
        let response = if row.constant {
            ui.add_enabled(false, field)
                .on_disabled_hover_text(t!("Constant: the same in every insert"))
        } else {
            ui.add(field)
        };
        if self.focus_first && self.focus == Some(i) {
            response.request_focus();
            self.focus_first = false;
        }
        if response.has_focus() || response.gained_focus() {
            self.focus = Some(i);
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            shown.submitted = true;
        }
    }
}

/// The preview's picture, made again only when what it shows changes.
#[derive(Default)]
struct Preview {
    /// The values and the marked row it was made for.
    made_for: Option<(Vec<String>, Option<usize>)>,
    texture: Option<egui::TextureHandle>,
}

impl Preview {
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        document: &Document,
        draft: &ValuesDraft,
        focus: Option<usize>,
    ) {
        let key = (draft.rows.iter().map(|r| r.text.clone()).collect(), focus);
        if self.made_for.as_ref() != Some(&key) {
            self.texture = picture(ui.ctx(), theme, document, draft, focus);
            self.made_for = Some(key);
        }
        let width = ui.available_width();
        let ratio =
            opendraft_canvas::preview::HEIGHT as f32 / opendraft_canvas::preview::WIDTH as f32;
        let height = (width * ratio).min(PREVIEW_HEIGHT);
        let size = egui::vec2(height / ratio, height);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let rect = egui::Rect::from_center_size(rect.center(), size);
        let [r, g, b] = opendraft_canvas::preview::BACKGROUND;
        ui.painter()
            .rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
        if let Some(texture) = &self.texture {
            egui::Image::new((texture.id(), size)).paint_at(ui, rect);
        }
        ui.painter().rect_stroke(
            rect,
            2.0,
            egui::Stroke::new(1.0_f32, theme.colors.border),
            egui::StrokeKind::Inside,
        );
    }
}

/// The block placed as the draft says, with the value of row `focus` (if
/// any) drawn on its own in the accent colour, even when invisible.
fn picture(
    ctx: &egui::Context,
    theme: &Theme,
    document: &Document,
    draft: &ValuesDraft,
    focus: Option<usize>,
) -> Option<egui::TextureHandle> {
    let focus = focus.filter(|i| draft.rows.get(*i).is_some_and(|r| !r.constant));
    let insert = Insert {
        block: draft.block.clone(),
        insertion: Point::default(),
        scale_x: draft.scale.0,
        scale_y: draft.scale.1,
        rotation: draft.rotation,
        attributes: draft.references_but(focus),
        dynamic: None,
        is_xref: false,
    };
    let marked: Vec<Object> = focus
        .and_then(|i| {
            let row = &draft.rows[i];
            let (_, definition) = draft
                .block
                .attribute_definitions()
                .find(|(_, d)| d.id == row.definition)?;
            let text = insert.attribute_text_in_drawing(&definition.text);
            Some(object(Entity::MText(Box::new(
                text.projection(&row.value().display()),
            ))))
        })
        .into_iter()
        .collect();
    let objects = [object(Entity::Insert(Box::new(insert)))];
    // The lighter accent, made for dark grounds like the preview's.
    let accent = theme.colors.accent_text;
    let picture = opendraft_canvas::preview_parts::render_marked(
        document,
        &objects,
        &marked,
        [accent.r(), accent.g(), accent.b()],
        opendraft_canvas::preview::Palette::Dark,
    )
    .ok()??;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [picture.width as usize, picture.height as usize],
        &picture.rgba,
    );
    Some(ctx.load_texture(
        "attribute_values_preview",
        image,
        egui::TextureOptions::LINEAR,
    ))
}

fn object(entity: Entity) -> Object {
    Object::new(
        EntityId(0),
        entity,
        Attributes::on_layer(LayerId::DEFAULT),
        None,
    )
}
