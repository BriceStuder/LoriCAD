//! The opposite corner of a box, like AutoCAD's `getcorner`: measured from a
//! base point, with both axes free, X and Y in dynamic input and, unless the
//! command draws its own, an outline of the box.

use loricad_core::{Entity, Point};

use crate::prompt::{Answer, Cancelled, DynamicDimensions, GhostStyle, Options};
use crate::Editor;

impl Editor {
    /// Ask for the corner opposite `base`. Keywords and a bare Enter come back
    /// as such. A ghost already on `options` (a rotated box, say) is kept.
    pub fn ask_corner(
        &self,
        base: Point,
        options: impl Into<Options<Point>>,
    ) -> Result<Answer<Point>, Cancelled> {
        let mut options = options
            .into()
            .base(base)
            .corner()
            .dimensions(DynamicDimensions::Cartesian);
        if options.ghost.is_none() {
            options = options.ghost(move |at| vec![Entity::Rectangle { min: base, max: at }]);
        }
        self.ask_point(options)
    }

    /// Like [`Editor::ask_corner`], for prompts with no keywords.
    pub fn get_corner(
        &self,
        base: Point,
        options: impl Into<Options<Point>>,
    ) -> Result<Point, Cancelled> {
        match self.ask_corner(base, options)? {
            Answer::Value(corner) => Ok(corner),
            _ => Err(Cancelled),
        }
    }
}

impl<T> Options<T> {
    /// Take the corner of a box. The base anchors relative input and the
    /// dimensions, and the pointer can move freely on both axes.
    pub fn corner(mut self) -> Self {
        self.rubber_band = false;
        self.no_ortho()
    }

    /// Suspend the axis lock for this point while still offering snaps.
    pub fn no_ortho(mut self) -> Self {
        self.no_ortho = true;
        self
    }

    /// Take the point where the pointer is: no object snaps, tracking or
    /// ortho (see [`Options::no_snap`]).
    pub fn no_snap(mut self) -> Self {
        self.no_snap = true;
        self
    }

    /// No dynamic input at the pointer for this prompt: no fields, prompt
    /// or coordinates there; the command line still takes typed answers.
    pub fn no_dynamic_input(mut self) -> Self {
        self.no_dynamic_input = true;
        self
    }

    /// Draw the ghost in the colours of a selection region.
    pub fn ghost_style(mut self, style: GhostStyle) -> Self {
        self.ghost_style = style;
        self
    }
}
