//! The Plot dialog's pictures as textures, uploaded again only when they
//! changed.

use std::sync::Arc;

use eframe::egui;
use loricad_core::plot::PlotSheet;

/// The preview of the whole page.
pub(super) const PAGE: &str = "plot_preview";
/// The sharp picture of the part in view.
pub(super) const DETAIL: &str = "plot_preview_detail";

/// What a texture was made from. The number alone is not enough: each dialog
/// counts its pictures from one, so the first picture of a dialog has the
/// number of the first one of the dialog before. Holding the sheet also keeps
/// another from being made at the same address.
type Kept = (u64, Arc<PlotSheet>, egui::TextureHandle);

/// The texture called `name` of picture number `serial` of `sheet`: the one
/// kept if it is of that picture, else a new one of `rgba`.
pub(super) fn of(
    ctx: &egui::Context,
    name: &'static str,
    (serial, sheet): (u64, &Arc<PlotSheet>),
    size: [usize; 2],
    rgba: &[u8],
) -> egui::TextureHandle {
    let id = egui::Id::unique(name);
    if let Some((number, of, texture)) = ctx.data(|d| d.get_temp::<Kept>(id)) {
        if number == serial && Arc::ptr_eq(&of, sheet) {
            return texture;
        }
    }
    let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba);
    let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp::<Kept>(id, (serial, Arc::clone(sheet), texture.clone())));
    texture
}

/// The dialog was closed: let go of its pictures and their sheets.
pub(super) fn forget(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        for name in [PAGE, DETAIL] {
            d.remove::<Kept>(egui::Id::unique(name));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> Arc<PlotSheet> {
        Arc::new(PlotSheet {
            pictures: Vec::new(),
            folder: None,
            width: 10.0,
            height: 10.0,
            paths: Vec::new(),
            fills: Vec::new(),
            notes: Vec::new(),
        })
    }

    #[test]
    fn the_first_picture_of_a_dialog_is_not_the_one_of_the_dialog_before() {
        let ctx = egui::Context::default();
        let (monochrome, colour) = (sheet(), sheet());
        for name in [PAGE, DETAIL] {
            let show = |serial, sheet| of(&ctx, name, (serial, sheet), [1, 1], &[0; 4]).id();
            let first = show(1, &monochrome);
            assert_eq!(show(1, &monochrome), first, "kept while nothing changed");
            let other = show(1, &colour);
            assert_ne!(other, first, "another dialog's first picture");
            assert_ne!(show(2, &colour), other, "the same sheet, drawn again");
        }
    }

    #[test]
    fn a_closed_dialog_keeps_no_sheet() {
        let ctx = egui::Context::default();
        let sheet = sheet();
        let _ = of(&ctx, PAGE, (1, &sheet), [1, 1], &[0; 4]);
        assert_eq!(Arc::strong_count(&sheet), 2);
        forget(&ctx);
        assert_eq!(Arc::strong_count(&sheet), 1);
    }
}
