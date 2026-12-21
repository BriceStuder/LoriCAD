//! The Performance page of Settings: how the drawing's kept picture behaves
//! (see `loricad_canvas::layer_cache`) and an optional readout of what a
//! frame costs. These describe the machine, so they are the user's settings
//! and never part of a drawing.

use eframe::egui;
use loricad_canvas::layer_cache::{AUTO_MIN_OBJECTS, DEFAULT_MEMORY_LIMIT, DEFAULT_SETTLE_MS};
use loricad_canvas::{CacheConfig, CacheMode, Renderer, ZoomShow};
use loricad_ui::{widgets, Theme};
use serde::{Deserialize, Serialize};

use crate::settings::Settings;
use rust_i18n::t;

/// The least and most, in megabytes, the kept picture of one drawing may use.
pub const MEMORY_LIMIT_MB_RANGE: (u32, u32) = (64, 2048);
/// The least and most, in milliseconds, the view must stand still before the
/// new picture of a pan or zoom is started.
pub const SETTLE_MS_RANGE: (u32, u32) = (0, 500);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PerformanceSettings {
    /// What draws the drawing: tiles, the GPU, or the GPU on real hardware.
    pub renderer: Renderer,
    /// Whether the picture of the drawing is kept between frames.
    pub drawing_cache: CacheMode,
    /// The most the kept picture of one drawing may take.
    pub memory_limit_mb: u32,
    /// How long the view stands still after a zoom before new tiles are started.
    pub settle_delay_ms: u32,
    /// What a zoom shows while its new tiles are made.
    pub zoom_show: ZoomShow,
    /// Show the frame time and cache use over the canvas.
    pub show_frame_time: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            renderer: Renderer::default(),
            drawing_cache: CacheMode::default(),
            memory_limit_mb: (DEFAULT_MEMORY_LIMIT >> 20) as u32,
            settle_delay_ms: DEFAULT_SETTLE_MS,
            zoom_show: ZoomShow::default(),
            show_frame_time: false,
        }
    }
}

impl PerformanceSettings {
    /// What the canvas is told.
    pub fn cache_config(&self) -> CacheConfig {
        CacheConfig {
            mode: self.drawing_cache,
            zoom: self.zoom_show,
            memory_limit: (self.memory_limit_mb as usize) << 20,
            settle_ms: self.settle_delay_ms,
        }
    }

    pub fn sanitized(mut self) -> Self {
        let (min, max) = MEMORY_LIMIT_MB_RANGE;
        self.memory_limit_mb = self.memory_limit_mb.clamp(min, max);
        let (least, most) = SETTLE_MS_RANGE;
        self.settle_delay_ms = self.settle_delay_ms.clamp(least, most);
        self
    }
}

pub(crate) fn hint(ui: &mut egui::Ui, theme: &Theme, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(theme.font_size_small)
            .color(theme.colors.text_weak),
    );
}

pub fn page(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    ui.columns(2, |cols| {
        cache_column(&mut cols[0], theme, draft);
        motion_column(&mut cols[1], theme, draft);
    });
}

/// A note under a group that only the tiles use, while the GPU draws.
fn tiles_only(ui: &mut egui::Ui, theme: &Theme, on_gpu: bool) {
    if on_gpu {
        hint(
            ui,
            theme,
            &t!("The GPU draws the drawing: this applies only when the tiles do."),
        );
    }
}

fn cache_column(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    let p = &mut draft.performance;
    let on_gpu = crate::renderer_settings::draws_on_gpu(p.renderer);
    widgets::group_box(ui, theme, &t!("Drawing cache"), |ui| {
        tiles_only(ui, theme, on_gpu);
        ui.add_enabled_ui(!on_gpu, |ui| cache_group(ui, theme, p));
    });
    ui.add_space(6.0);
    widgets::group_box(ui, theme, &t!("Diagnostics"), |ui| {
        ui.checkbox(
            &mut p.show_frame_time,
            t!("Show frame time and cache use on the canvas"),
        );
        hint(
            ui,
            theme,
            &t!("Off by default; nothing is measured while it is off."),
        );
    });
    ui.add_space(6.0);
    if widgets::secondary_button(ui, theme, &t!("Reset to defaults")).clicked() {
        *p = PerformanceSettings::default();
    }
}

fn cache_group(ui: &mut egui::Ui, theme: &Theme, p: &mut PerformanceSettings) {
    hint(
        ui,
        theme,
        &t!("Keeps the picture of your drawing between frames, so moving the pointer, hovering and selecting stay quick in large drawings. It uses memory."),
    );
    ui.add_space(4.0);
    let automatic = t!(
        "Automatic: for drawings of %{count} objects or more",
        count = AUTO_MIN_OBJECTS
    );
    ui.radio_value(&mut p.drawing_cache, CacheMode::Automatic, automatic);
    ui.radio_value(&mut p.drawing_cache, CacheMode::On, t!("Always on"));
    ui.radio_value(
        &mut p.drawing_cache,
        CacheMode::Off,
        t!("Off: paint the drawing afresh every frame"),
    );
    hint(
        ui,
        theme,
        &t!("Turn it off if a drawing ever looks wrong, and tell us what you saw."),
    );
    ui.add_space(6.0);
    let (min, max) = MEMORY_LIMIT_MB_RANGE;
    ui.horizontal(|ui| {
        ui.label(t!("Memory limit"));
        ui.add(
            egui::Slider::new(&mut p.memory_limit_mb, min..=max)
                .logarithmic(true)
                .suffix(" MB"),
        );
    });
    hint(
        ui,
        theme,
        &t!("The most the kept picture of one drawing may take. A drawing that needs more is painted without it."),
    );
}

fn motion_column(ui: &mut egui::Ui, theme: &Theme, draft: &mut Settings) {
    crate::renderer_settings::group(ui, theme, &mut draft.performance.renderer);
    ui.add_space(6.0);
    let p = &mut draft.performance;
    let on_gpu = crate::renderer_settings::draws_on_gpu(p.renderer);
    widgets::group_box(ui, theme, &t!("While zooming"), |ui| {
        tiles_only(ui, theme, on_gpu);
        ui.add_enabled_ui(!on_gpu, |ui| zoom_group(ui, theme, p));
    });
}

fn zoom_group(ui: &mut egui::Ui, theme: &Theme, p: &mut PerformanceSettings) {
    hint(
        ui,
        theme,
        &t!("A large drawing is drawn in tiles made on several threads. A pan or an edit makes only the tiles it touches; a zoom makes them all again."),
    );
    ui.add_space(4.0);
    ui.radio_value(
        &mut p.zoom_show,
        ZoomShow::WhenReady,
        t!("Show the zoom when its picture is ready"),
    );
    ui.radio_value(
        &mut p.zoom_show,
        ZoomShow::AtOnce,
        t!("Show the zoom at once, stretching the old picture"),
    );
    hint(
        ui,
        theme,
        &t!("When ready, the view waits for the new picture and changes in one step, with no flicker; at once, it follows the wheel and sharpens a moment later."),
    );
    ui.add_space(6.0);
    let (least, most) = SETTLE_MS_RANGE;
    ui.horizontal(|ui| {
        ui.label(t!("Settle delay"));
        ui.add(egui::Slider::new(&mut p.settle_delay_ms, least..=most).suffix(" ms"));
    });
    hint(
        ui,
        theme,
        &t!("How long the view must stand still after a zoom before the new tiles are started, so that a quick turn of the wheel makes them once."),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_canvas_defaults() {
        assert_eq!(
            PerformanceSettings::default().cache_config(),
            CacheConfig::default()
        );
        assert!(!PerformanceSettings::default().show_frame_time);
    }

    #[test]
    fn the_memory_limit_is_kept_in_range() {
        let p = PerformanceSettings {
            settle_delay_ms: 99_999,
            ..Default::default()
        };
        assert_eq!(p.sanitized().settle_delay_ms, SETTLE_MS_RANGE.1);
        let (min, max) = MEMORY_LIMIT_MB_RANGE;
        for (given, want) in [(0, min), (1, min), (512, 512), (999_999, max)] {
            let p = PerformanceSettings {
                memory_limit_mb: given,
                ..Default::default()
            };
            assert_eq!(p.sanitized().memory_limit_mb, want);
        }
        let p = PerformanceSettings {
            memory_limit_mb: 100,
            ..Default::default()
        };
        assert_eq!(p.cache_config().memory_limit, 100 << 20);
    }

    #[test]
    fn saved_settings_without_the_page_load_its_defaults() {
        let old = r#"{"show_grid": false, "zoom_speed": 150}"#;
        let loaded = Settings::from_json(old);
        assert_eq!(loaded.performance, PerformanceSettings::default());
        assert!(!loaded.show_grid);
    }

    #[test]
    fn the_page_round_trips_and_a_bad_value_costs_only_itself() {
        let settings = Settings {
            performance: PerformanceSettings {
                drawing_cache: CacheMode::Off,
                memory_limit_mb: 1024,
                settle_delay_ms: 250,
                zoom_show: ZoomShow::AtOnce,
                show_frame_time: true,
                renderer: loricad_canvas::Renderer::Automatic,
            },
            ..Settings::default()
        };
        let text = serde_json::to_string(&settings).unwrap();
        assert_eq!(Settings::from_json(&text).performance, settings.performance);
        let bad = r#"{"show_grid": false, "performance": {"drawing_cache": "sideways"}}"#;
        let loaded = Settings::from_json(bad);
        assert_eq!(loaded.performance, PerformanceSettings::default());
        assert!(!loaded.show_grid);
    }

    #[test]
    fn the_settings_dialog_lists_the_page_before_automation() {
        let tabs = crate::settings_ui::tabs();
        let at = |name: &str| tabs.iter().position(|t| t.as_ref() == name);
        assert_eq!(at("Performance"), Some(4));
        assert_eq!(at("Automation"), Some(5));
        assert_eq!(at("Plugins"), Some(6));
        assert_eq!(at("Updates"), Some(7));
    }
}
