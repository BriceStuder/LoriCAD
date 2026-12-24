//! The kinds of definition shown through the shared `shelf` code (linetypes,
//! text styles), and what the window does with the one shown. A new kind
//! adds a line to [`Shelves`], to `with_shelf!`, to [`Shelves::take`], to the
//! [`Place`] helpers and to the two functions that go through every kind's
//! state; the rest of the window goes through these.

use eframe::egui;
use loricad_content::library::{
    DimStyleDef, DimStyles, MLeaderStyleDef, MLeaderStyles, TableStyleDef, TableStyles,
    TextStyleDef, TextStyles,
};
use loricad_core::linetype::LinetypeDef;
use loricad_ui::Theme;

use super::actions::Action;
use super::shelf::{self, ShelfAction, ShelfKind, ShelfPlace, ShelfSnap};
use super::{Env, Linetypes, Loaded, Place, Window};

/// The kind shown, with its place and what it shows of it this frame.
pub(super) enum Shelves {
    Linetypes(ShelfPlace, ShelfSnap<LinetypeDef>),
    TextStyles(ShelfPlace, ShelfSnap<TextStyleDef>),
    DimStyles(ShelfPlace, ShelfSnap<DimStyleDef>),
    MLeaderStyles(ShelfPlace, ShelfSnap<MLeaderStyleDef>),
    TableStyles(ShelfPlace, ShelfSnap<TableStyleDef>),
}

/// Runs `$body` with `$k` the kind of `$shown`, and `$place` and `$snap`
/// its place and snapshot.
macro_rules! with_shelf {
    ($shown:expr, $k:ident, $place:ident, $snap:ident => $body:expr) => {
        match $shown {
            Shelves::Linetypes($place, $snap) => {
                type $k = Linetypes;
                let _ = (&$place, &$snap);
                $body
            }
            Shelves::TextStyles($place, $snap) => {
                type $k = TextStyles;
                let _ = (&$place, &$snap);
                $body
            }
            Shelves::DimStyles($place, $snap) => {
                type $k = DimStyles;
                let _ = (&$place, &$snap);
                $body
            }
            Shelves::MLeaderStyles($place, $snap) => {
                type $k = MLeaderStyles;
                let _ = (&$place, &$snap);
                $body
            }
            Shelves::TableStyles($place, $snap) => {
                type $k = TableStyles;
                let _ = (&$place, &$snap);
                $body
            }
        }
    };
}

/// What the toolbar shows for the kind shown.
pub(super) struct Bar {
    /// The search's hint (an English key).
    pub search: &'static str,
    /// The Import button's tip and what it asks for, if the kind imports.
    pub import: Option<(&'static str, Action)>,
    /// The button that opens the kind's own manager from This drawing: its
    /// icon, its tip and what it asks for.
    pub manager: Option<(char, &'static str, Action)>,
    /// The kind can be shown as thumbnails.
    pub pictures: bool,
}

impl Shelves {
    /// The kind shown in `window`, if it is one of these.
    pub(super) fn take(window: &Window, env: &Env) -> Option<Self> {
        let search = &window.search;
        Some(match &window.place {
            Place::Linetypes(p) => {
                let snap = shelf::take::<Linetypes>(p, &window.linetypes, search, env);
                Self::Linetypes(p.clone(), snap)
            }
            Place::TextStyles(p) => {
                let snap = shelf::take::<TextStyles>(p, &window.text_styles, search, env);
                Self::TextStyles(p.clone(), snap)
            }
            Place::DimStyles(p) => {
                let snap = shelf::take::<DimStyles>(p, &window.dim_styles, search, env);
                Self::DimStyles(p.clone(), snap)
            }
            Place::MLeaderStyles(p) => {
                let snap = shelf::take::<MLeaderStyles>(p, &window.mleader_styles, search, env);
                Self::MLeaderStyles(p.clone(), snap)
            }
            Place::TableStyles(p) => {
                let snap = shelf::take::<TableStyles>(p, &window.table_styles, search, env);
                Self::TableStyles(p.clone(), snap)
            }
            _ => return None,
        })
    }

    pub(super) fn bar(&self) -> Bar {
        with_shelf!(self, K, place, _snap => Bar {
            search: K::WORDS.search,
            import: K::pick_file()
                .map(|_| (K::WORDS.import_tip, K::act(ShelfAction::PickFile))),
            manager: K::MANAGER
                .filter(|_| *place == ShelfPlace::Drawing)
                .map(|(_, tip)| (K::WORDS.icon, tip, K::act(ShelfAction::OpenManager))),
            pictures: K::PICTURES,
        })
    }

    /// How many folders and definitions the contents show.
    pub(super) fn count(&self) -> usize {
        with_shelf!(self, _K, _place, snap => snap.subfolders.len() + snap.items.len())
    }
}

impl Place {
    /// The place within a kind's part of the tree.
    pub(super) fn shelf(&self) -> Option<&ShelfPlace> {
        match self {
            Place::Linetypes(p)
            | Place::TextStyles(p)
            | Place::DimStyles(p)
            | Place::MLeaderStyles(p)
            | Place::TableStyles(p) => Some(p),
            _ => None,
        }
    }

    /// The place `to` of the same kind.
    pub(super) fn with_shelf(&self, to: ShelfPlace) -> Option<Place> {
        match self {
            Place::Linetypes(_) => Some(Place::Linetypes(to)),
            Place::TextStyles(_) => Some(Place::TextStyles(to)),
            Place::DimStyles(_) => Some(Place::DimStyles(to)),
            Place::MLeaderStyles(_) => Some(Place::MLeaderStyles(to)),
            Place::TableStyles(_) => Some(Place::TableStyles(to)),
            _ => None,
        }
    }
}

impl Window {
    pub(super) fn shelf_tree(
        &self,
        ui: &mut egui::Ui,
        theme: &Theme,
        shown: &Shelves,
        actions: &mut Vec<Action>,
    ) {
        let here = &self.place;
        with_shelf!(shown, K, _place, snap => shelf::tree::show::<K>(ui, theme, here, snap, actions));
    }

    pub(super) fn shelf_details_of(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        shown: &Shelves,
        actions: &mut Vec<Action>,
    ) {
        with_shelf!(shown, K, _place, snap => self.shelf_details::<K>(ui, theme, snap, actions));
    }

    pub(super) fn shelf_contents_of(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        shown: &Shelves,
        actions: &mut Vec<Action>,
    ) {
        with_shelf!(shown, K, place, snap => self.shelf_contents::<K>(ui, theme, place, snap, actions));
    }

    /// The status line's question about the kind shown; true when one is
    /// shown.
    pub(super) fn shelf_question(
        &self,
        ui: &mut egui::Ui,
        shown: &Shelves,
        actions: &mut Vec<Action>,
    ) -> bool {
        with_shelf!(shown, K, _place, _snap => {
            self.shelf_waiting::<K>(ui, actions) || self.shelf_offer::<K>(ui, actions)
        })
    }

    /// Forgets what was chosen, typed or asked in every kind.
    pub(super) fn leave_shelves(&mut self) {
        self.linetypes.leave();
        self.text_styles.leave();
        self.dim_styles.leave();
        self.mleader_styles.leave();
        self.table_styles.leave();
    }

    /// Whether a name is being typed in one of the kinds.
    pub(super) fn typing_in_shelves(&self) -> bool {
        self.linetypes.editing.is_some()
            || self.text_styles.editing.is_some()
            || self.dim_styles.editing.is_some()
            || self.mleader_styles.editing.is_some()
            || self.table_styles.editing.is_some()
    }

    /// Takes the app's answer to a kind's request to load a definition into
    /// the drawing: says it, or asks whether to replace the drawing's own.
    pub fn shelf_loaded<K: ShelfKind>(&mut self, answer: Loaded) {
        match answer {
            Loaded::Said(said) => self.status = said,
            Loaded::Differs(name) => K::state(self).offer = Some(name),
        }
    }
}
