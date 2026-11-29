//! The Attach Image dialog `IMAGEATTACH` opens, laid out as AutoCAD's: the
//! name and path on top (the file chooser opens first, as AutoCAD's does), a
//! preview with the picture's size and resolution beside the path type, and
//! the insertion point, scale and rotation below, each "specified on-screen"
//! or typed. Anything left on-screen is asked in the drawing after OK.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

use eframe::egui;
use opendraft_commands::{Reply, Wants};
use opendraft_core::{ImageAttachDraft, Point, XrefPathType};
use opendraft_raster::RasterProbe;
use opendraft_ui::widgets;
use rust_i18n::t;

use super::OpenDraftApp;

const WIDTH: f32 = 560.0;
const PICTURES: (&str, &[&str]) = ("Images", &["png", "jpg", "jpeg", "bmp", "tif", "tiff"]);
/// The longest side of the preview, in pixels.
const PREVIEW_SIDE: u32 = 256;
/// A picture with more pixels than this is not read for the preview.
const PREVIEW_MAX_PIXELS: u64 = 25_000_000;

/// The dialog while it is open.
pub(crate) struct Attaching {
    pub(crate) draft: ImageAttachDraft,
    /// The path text the file below was looked at for.
    looked_at: String,
    /// What the header of that file says, or why it cannot be attached.
    file: Option<Result<RasterProbe, String>>,
    preview: Option<egui::TextureHandle>,
    loading: Option<Receiver<Result<egui::ColorImage, String>>>,
    /// The file chooser has been offered once.
    asked: bool,
}

impl Attaching {
    fn new(draft: ImageAttachDraft) -> Self {
        Self {
            draft,
            looked_at: String::new(),
            file: None,
            preview: None,
            loading: None,
            asked: false,
        }
    }

    /// Read the header of the file the path names, and start its preview,
    /// when the path has changed since the last look.
    fn look(&mut self, ctx: &egui::Context, host: Option<&Path>) {
        if self.draft.source_path == self.looked_at {
            return;
        }
        self.looked_at = self.draft.source_path.clone();
        self.preview = None;
        self.loading = None;
        self.file = None;
        let typed = self.draft.source_path.trim();
        if typed.is_empty() {
            return;
        }
        let host_text = host.map(|h| h.to_string_lossy().into_owned());
        if let Some(why) = crate::xref_source::source_problem(typed, host_text.as_deref()) {
            self.file = Some(Err(why));
            return;
        }
        let Ok(file) = opendraft_files::resolve(typed, host) else {
            return;
        };
        match opendraft_raster::probe(&file) {
            Ok(probe) => {
                if u64::from(probe.width) * u64::from(probe.height) <= PREVIEW_MAX_PIXELS {
                    self.loading = Some(read_preview(ctx, file));
                }
                self.file = Some(Ok(probe));
            }
            Err(why) => self.file = Some(Err(why.to_string())),
        }
    }

    /// Take the preview once the worker has it.
    fn collect(&mut self, ctx: &egui::Context) {
        let Some(loading) = &self.loading else {
            return;
        };
        if let Ok(done) = loading.try_recv() {
            self.loading = None;
            if let Ok(image) = done {
                self.preview =
                    Some(ctx.load_texture("image-attach-preview", image, Default::default()));
            }
        }
    }

    /// Why OK is not available, or `None`.
    fn problem(&self) -> Option<String> {
        if let Some(why) = self.draft.problem() {
            return Some(why);
        }
        match &self.file {
            Some(Err(why)) => Some(why.clone()),
            Some(Ok(_)) => None,
            None => Some(t!("Choose an image file.").into_owned()),
        }
    }

    /// A file was chosen: use it, and name the image for it unless the name
    /// was changed by hand.
    fn choose(&mut self, path: &Path) {
        let old = stem(&self.draft.source_path);
        if self.draft.name.trim().is_empty() || self.draft.name == old {
            self.draft.name = stem(&path.to_string_lossy());
        }
        self.draft.source_path = path.to_string_lossy().into_owned();
    }
}

impl OpenDraftApp {
    pub(super) fn image_attach_window(&mut self, ctx: &egui::Context) {
        let wanted = self
            .state
            .waiting()
            .filter(|ask| ask.wants == Wants::ImageAttachDialog)
            .map(|ask| ask.image_attach.clone());
        let Some(start) = wanted else {
            self.state.command_dialogs.image_attach = None;
            return;
        };
        if self.state.command_dialogs.image_attach.is_none() {
            self.state.command_dialogs.image_attach = start.map(|draft| Attaching::new(*draft));
        }
        let Some(mut dialog) = self.state.command_dialogs.image_attach.take() else {
            return;
        };
        let dir = self.state.xref_host_dir().map(PathBuf::from);
        if !dialog.asked {
            dialog.asked = true;
            if dialog.draft.source_path.trim().is_empty() {
                match self.state.picker.open_file(
                    &t!("Select Image File"),
                    dir.as_deref(),
                    PICTURES,
                ) {
                    Some(path) => dialog.choose(&path),
                    None => {
                        self.state.cancel_command();
                        return;
                    }
                }
            }
        }
        dialog.look(ctx, dir.as_deref());
        dialog.collect(ctx);
        let problem = dialog.problem();
        let picker = &mut self.state.picker;
        let theme = &self.theme;
        let (mut open, mut accepted, mut cancel) = (true, false, false);

        widgets::dialog(ctx, theme, &t!("Attach Image"), &mut open, WIDTH, |ui| {
            name_and_path(ui, theme, &mut dialog, picker.as_mut(), dir.as_deref());
            ui.add_space(8.0);
            ui.columns(2, |columns| {
                widgets::group_box(&mut columns[0], theme, &t!("Preview"), |ui| {
                    preview(ui, &dialog);
                });
                widgets::group_box(&mut columns[1], theme, &t!("Path Type"), |ui| {
                    let kind = &mut dialog.draft.path_type;
                    ui.radio_value(kind, XrefPathType::Full, t!("Full path"));
                    ui.radio_value(kind, XrefPathType::Relative, t!("Relative path"));
                    ui.radio_value(kind, XrefPathType::NoPath, t!("No path"));
                });
            });
            ui.add_space(8.0);
            let draft = &mut dialog.draft;
            ui.columns(3, |columns| {
                widgets::group_box(&mut columns[0], theme, &t!("Insertion Point"), |ui| {
                    insertion(ui, theme, &mut draft.insertion);
                });
                widgets::group_box(&mut columns[1], theme, &t!("Scale"), |ui| {
                    scale(ui, theme, &mut draft.scale);
                });
                widgets::group_box(&mut columns[2], theme, &t!("Rotation"), |ui| {
                    rotation(ui, theme, &mut draft.rotation);
                });
            });
            ui.add_space(6.0);
            if let Some(why) = problem.as_ref() {
                ui.colored_label(ui.visuals().error_fg_color, why);
            }
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(problem.is_none(), |ui| {
                        if widgets::primary_button(ui, theme, &t!("OK")).clicked() {
                            accepted = true;
                        }
                    });
                    cancel = widgets::secondary_button(ui, theme, &t!("Cancel")).clicked();
                });
            });
        });

        if accepted {
            // The label was drawn with last frame's draft; check the accepted one.
            if dialog.problem().is_some() {
                self.state.command_dialogs.image_attach = Some(dialog);
            } else {
                self.state.command_dialogs.image_attach = None;
                self.state.reply(Reply::ImageAttach(Box::new(dialog.draft)));
            }
        } else if cancel || !open {
            self.state.command_dialogs.image_attach = None;
            self.state.cancel_command();
        } else {
            self.state.command_dialogs.image_attach = Some(dialog);
        }
    }
}

/// Decode and shrink the picture off the UI thread.
fn read_preview(ctx: &egui::Context, file: PathBuf) -> Receiver<Result<egui::ColorImage, String>> {
    let (send, receive) = channel();
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("opendraft-image-preview".into())
        .spawn(move || {
            let read = opendraft_raster::decode(&file)
                .map_err(|why| why.to_string())
                .map(|bitmap| {
                    let small = bitmap.downsampled(PREVIEW_SIDE);
                    let size = [small.width() as usize, small.height() as usize];
                    egui::ColorImage::from_rgba_unmultiplied(size, small.rgba())
                });
            let _ = send.send(read);
            ctx.request_repaint();
        });
    if spawned.is_err() {
        let (_, none) = channel();
        return none;
    }
    receive
}

fn name_and_path(
    ui: &mut egui::Ui,
    theme: &opendraft_ui::Theme,
    dialog: &mut Attaching,
    picker: &mut dyn crate::picker::FilePicker,
    dir: Option<&Path>,
) {
    egui::Grid::new("image_attach_source")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label(t!("Name:"));
            ui.add(egui::TextEdit::singleline(&mut dialog.draft.name).desired_width(f32::INFINITY));
            ui.end_row();
            ui.label(t!("Path:"));
            ui.horizontal(|ui| {
                let room = (ui.available_width() - 88.0).max(120.0);
                let typed =
                    egui::TextEdit::singleline(&mut dialog.draft.source_path).desired_width(room);
                if ui.add(typed).changed() {
                    let name = stem(&dialog.draft.source_path);
                    if !name.is_empty() && dialog.draft.name.trim().is_empty() {
                        dialog.draft.name = name;
                    }
                }
                if widgets::secondary_button(ui, theme, &t!("Browse...")).clicked() {
                    if let Some(path) = picker.open_file(&t!("Select Image File"), dir, PICTURES) {
                        dialog.choose(&path);
                    }
                }
            });
            ui.end_row();
        });
}

/// The picture shrunk to fit, with its size and resolution under it.
fn preview(ui: &mut egui::Ui, dialog: &Attaching) {
    let room = egui::vec2(ui.available_width().min(220.0), 120.0);
    let (rect, _) = ui.allocate_exact_size(room, egui::Sense::hover());
    match (&dialog.preview, &dialog.file) {
        (Some(texture), _) => {
            let size = texture.size_vec2();
            let fit = (room.x / size.x).min(room.y / size.y).min(1.0);
            let shown = egui::Rect::from_center_size(rect.center(), size * fit);
            ui.painter().image(
                texture.id(),
                shown,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        (None, Some(Ok(_))) if dialog.loading.is_none() => {
            ui.put(rect, egui::Label::new(t!("No preview")));
        }
        (None, Some(Ok(_))) => {
            ui.put(rect, egui::Spinner::new());
        }
        _ => {}
    }
    if let Some(Ok(probe)) = &dialog.file {
        ui.label(t!(
            "%{width} x %{height} pixels",
            width = probe.width,
            height = probe.height
        ));
        ui.label(match probe.dpi {
            Some((x, y)) if (x - y).abs() < 0.5 => t!("Resolution: %{dpi} dpi", dpi = x.round()),
            Some((x, y)) => t!("Resolution: %{x} x %{y} dpi", x = x.round(), y = y.round()),
            None => t!("Resolution: not recorded"),
        });
    }
}

fn stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn insertion(ui: &mut egui::Ui, theme: &opendraft_ui::Theme, value: &mut Option<Point>) {
    specify_on_screen(ui, value, || Point::new(0.0, 0.0));
    if let Some(point) = value.as_mut() {
        egui::Grid::new("image_attach_point")
            .num_columns(2)
            .spacing([6.0, 4.0])
            .show(ui, |ui| {
                ui.label("X:");
                widgets::number_field(ui, theme, &mut point.x, "", 0.1);
                ui.end_row();
                ui.label("Y:");
                widgets::number_field(ui, theme, &mut point.y, "", 0.1);
                ui.end_row();
            });
    }
}

fn scale(ui: &mut egui::Ui, theme: &opendraft_ui::Theme, value: &mut Option<f64>) {
    specify_on_screen(ui, value, || 1.0);
    if let Some(factor) = value.as_mut() {
        widgets::number_field(ui, theme, factor, "", 0.1);
    }
}

fn rotation(ui: &mut egui::Ui, theme: &opendraft_ui::Theme, value: &mut Option<f64>) {
    specify_on_screen(ui, value, || 0.0);
    if let Some(angle) = value.as_mut() {
        let mut degrees = angle.to_degrees();
        if widgets::number_field(ui, theme, &mut degrees, "\u{b0}", 1.0).changed() {
            *angle = degrees.to_radians();
        }
    }
}

/// The "Specify On-screen" switch for one group: an on-screen value is
/// `None`, and turning the switch off starts the typed value from `typed`.
fn specify_on_screen<T>(ui: &mut egui::Ui, value: &mut Option<T>, typed: impl FnOnce() -> T) {
    let mut on_screen = value.is_none();
    if ui
        .checkbox(&mut on_screen, t!("Specify On-screen"))
        .changed()
    {
        *value = if on_screen { None } else { Some(typed()) };
    }
}
