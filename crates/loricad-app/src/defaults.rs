//! What the commands remember between uses (the last rectangle rounding, the
//! last text height...): one value owned by the application and handed to every
//! command it starts, so no command reads hidden global state. The sections
//! are saved with the user's settings.

use std::sync::{Arc, Mutex};

use loricad_commands::Editor;

use crate::state::AppState;
use crate::{
    attribute_memory, donut_cmd, hatch_memory, overkill_memory, pedit_memory, polygon_cmd,
    purge_memory, rect_memory, spline_memory, text_memory, trim_memory,
};

/// One remembered section, shared between the application and the commands
/// running on their own threads.
#[derive(Default)]
pub struct Slot<T>(Mutex<T>);

impl<T: Clone> Slot<T> {
    pub fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }

    /// The section as it is now.
    pub fn get(&self) -> T {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Change the section; used by a command's options, the system variables
    /// and loading the user's settings.
    pub fn change<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
        change(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

#[derive(Default)]
pub struct CommandDefaults {
    pub attribute: Slot<attribute_memory::Memory>,
    pub donut: Slot<donut_cmd::Memory>,
    pub hatch: Slot<hatch_memory::Memory>,
    /// `ARRAYASSOCIATIVITY` turned off: arrays are made without a record.
    pub array_plain: Slot<bool>,
    /// The array whose source objects are being edited (not saved).
    pub array_source: crate::array_source::SourceEditing,
    /// The option the Array tab's buttons answer ARRAYEDIT's first prompt
    /// with (not saved).
    pub array_first: Slot<crate::array_cmd::FirstOption>,
    pub matching: Slot<crate::match_props::Matching>,
    pub overkill: Slot<loricad_core::overkill::Settings>,
    pub pedit: Slot<pedit_memory::Memory>,
    pub polygon: Slot<polygon_cmd::Memory>,
    pub purge: Slot<purge_memory::Memory>,
    pub rect: Slot<rect_memory::Memory>,
    pub spline: Slot<spline_memory::Memory>,
    /// The spelling check: its language, options and the user's own words.
    pub spell: Slot<crate::spell_memory::Memory>,
    /// The spelling dictionaries (English built in; the rest as they are added).
    pub dictionaries: crate::spell_dictionaries::SharedDictionaries,
    pub text: Slot<text_memory::Memory>,
    pub trim: Slot<trim_memory::Memory>,
    /// The margin of every side of a new layout, in mm: the user setting
    /// `plot_margins_mm`, kept here for the LAYOUT command (not saved here).
    pub plot_margins: Slot<f64>,
    /// The user's list of viewport scales (the setting `viewport_scales`), kept
    /// here for the commands that make a viewport (not saved here).
    pub viewport_scales: Slot<Vec<f64>>,
    /// Whether the scale zones are shown (the setting `show_scale_zones`): the
    /// annotation commands take sizes from them only then (not saved here).
    pub zones_shown: Slot<bool>,
    /// The block library of the Content Manager, opened on first use.
    pub library: crate::content_library::LibraryHandle,
    /// The blocks last inserted, for the Blocks palette's Recent tab.
    pub recent_blocks: Slot<Vec<crate::blocks_palette::recent::RecentBlock>>,
}

impl CommandDefaults {
    /// The saved sections, keeping the default for anything missing.
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        Self {
            attribute: Slot::new(attribute_memory::load(storage)),
            donut: Slot::default(),
            array_plain: Slot::default(),
            array_source: Default::default(),
            array_first: Slot::default(),
            hatch: Slot::new(hatch_memory::load(storage)),
            matching: Slot::default(),
            overkill: Slot::new(overkill_memory::load(storage)),
            pedit: Slot::new(pedit_memory::load(storage)),
            polygon: Slot::default(),
            purge: Slot::new(purge_memory::load(storage)),
            rect: Slot::new(rect_memory::load(storage)),
            spline: Slot::new(spline_memory::load(storage)),
            spell: Slot::new(crate::spell_memory::load(storage)),
            dictionaries: Default::default(),
            text: Slot::new(text_memory::load(storage)),
            trim: Slot::new(trim_memory::load(storage)),
            plot_margins: Slot::default(),
            viewport_scales: Slot::default(),
            zones_shown: Slot::default(),
            library: Default::default(),
            recent_blocks: Slot::new(crate::blocks_palette::recent::load(storage)),
        }
    }

    /// Write the sections for the next run.
    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        attribute_memory::save(&self.attribute.get(), storage);
        hatch_memory::save(&self.hatch.get(), storage);
        overkill_memory::save(&self.overkill.get(), storage);
        pedit_memory::save(&self.pedit.get(), storage);
        purge_memory::save(&self.purge.get(), storage);
        rect_memory::save(&self.rect.get(), storage);
        spline_memory::save(&self.spline.get(), storage);
        crate::spell_memory::save(&self.spell.get(), storage);
        text_memory::save(&self.text.get(), storage);
        trim_memory::save(&self.trim.get(), storage);
        crate::blocks_palette::recent::save(&self.recent_blocks.get(), storage);
    }
}

impl AppState {
    /// What commands remember between uses.
    pub fn defaults(&self) -> &Arc<CommandDefaults> {
        &self.defaults
    }

    /// Make `settings` the user's settings, and hand the commands what they
    /// read of them (the margins of a new layout, the viewport scales).
    pub fn set_settings(&mut self, settings: crate::settings::Settings) {
        let margins = settings.plot_margins_mm;
        self.defaults.plot_margins.change(|m| *m = margins);
        let scales = crate::viewport_scale::listed(&settings.viewport_scales);
        self.defaults.viewport_scales.change(|s| *s = scales);
        let zones = settings.show_scale_zones;
        self.defaults.zones_shown.change(|z| *z = zones);
        self.settings = settings;
    }

    /// Use `defaults` (read from the saved settings) from now on.
    pub fn set_defaults(&mut self, defaults: Arc<CommandDefaults>) {
        self.defaults = defaults;
    }
}

/// How a command reaches its defaults.
pub trait EditorDefaults {
    /// The application's defaults. A command started without them (a test of
    /// the command library alone) gets a fresh set that nothing else sees.
    fn defaults(&self) -> Arc<CommandDefaults>;
}

impl EditorDefaults for Editor {
    fn defaults(&self) -> Arc<CommandDefaults> {
        self.context().get().unwrap_or_default()
    }
}
