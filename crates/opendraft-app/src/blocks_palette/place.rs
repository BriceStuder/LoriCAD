//! Placing a block chosen in the Blocks palette: the palette's scale and
//! angle, the angle asked on screen when the palette says so, and the same
//! block offered again after each one when Repeat placement is ticked.
//! Each block placed is its own undo step.

use std::sync::Arc;

use opendraft_commands::{Answer, Cancelled, Editor, NumberOptions, PointOptions};
use opendraft_core::{BlockDef, InsertUnits, Point};
use opendraft_ui::key;
use serde::{Deserialize, Serialize};

use crate::attribute_prompt::ask_values;
use crate::insert_cmd::{get_factor, placed};

/// The palette's insertion options, kept with the user's settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InsertOptions {
    pub scale_x: f64,
    pub scale_y: f64,
    /// Y follows X (the Y field is greyed).
    pub uniform: bool,
    /// The angle is asked after the point, with a rubber band from it.
    pub rotate_on_screen: bool,
    /// The angle used otherwise, in degrees from the coordinate system's X axis.
    pub angle: f64,
    /// After each block, the same block is offered again until Enter.
    pub repeat: bool,
}

impl Default for InsertOptions {
    fn default() -> Self {
        Self {
            scale_x: 1.0,
            scale_y: 1.0,
            uniform: true,
            rotate_on_screen: false,
            angle: 0.0,
            repeat: false,
        }
    }
}

/// A scale factor the palette may use: finite and not zero.
pub fn usable_factor(factor: f64) -> bool {
    factor.is_finite() && factor != 0.0
}

impl InsertOptions {
    /// The X and Y factors chosen, before the block's unit is accounted for.
    pub fn scale(&self) -> (f64, f64) {
        let x = if usable_factor(self.scale_x) {
            self.scale_x
        } else {
            1.0
        };
        let y = if self.uniform || !usable_factor(self.scale_y) {
            x
        } else {
            self.scale_y
        };
        (x, y)
    }

    /// The fixed angle in radians, or zero when it is not a number.
    fn angle_radians(&self) -> f64 {
        if self.angle.is_finite() {
            self.angle.to_radians()
        } else {
            0.0
        }
    }
}

/// Where one block goes and how, before its attributes are asked.
struct Placement {
    at: Point,
    scale: (f64, f64),
    rotation: f64,
    /// Rotate was chosen at the point prompt: the angle is not asked again.
    turned: bool,
}

/// Places `block` as the palette's `options` say, once or until Enter.
pub fn place(
    ed: &mut Editor,
    block: Arc<BlockDef>,
    options: InsertOptions,
) -> Result<(), Cancelled> {
    let from = block.unit;
    let units = ed.read(move |doc| InsertUnits::ratio(from, doc.units().insert))?;
    // Level with the coordinate system's X axis, then turned by the palette's angle.
    let level = ed.read(|doc| doc.ccs().angle)?;
    loop {
        let Some(mut placement) = ask_point(ed, &block, &options, level, units)? else {
            return Ok(());
        };
        if options.rotate_on_screen && !placement.turned {
            placement.rotation = ask_angle(ed, &block, &placement, level, units)?;
        }
        let attributes = ask_values(ed, &block)?;
        let scale = (placement.scale.0 * units, placement.scale.1 * units);
        let entity = placed(&block, placement.at, scale, placement.rotation, attributes);
        ed.transaction("Insert", move |tx| {
            tx.add(entity);
            Ok(())
        })?;
        if !options.repeat {
            return Ok(());
        }
    }
}

/// The insertion point, with Scale and Rotate before it for this block only.
/// `None` when the user presses Enter.
fn ask_point(
    ed: &Editor,
    block: &Arc<BlockDef>,
    options: &InsertOptions,
    level: f64,
    units: f64,
) -> Result<Option<Placement>, Cancelled> {
    let mut scale = options.scale();
    let mut rotation = level + options.angle_radians();
    let mut turned = false;
    loop {
        let (shown, s, r) = (block.clone(), (scale.0 * units, scale.1 * units), rotation);
        let prompt = PointOptions::new(key!("Specify insertion point"))
            .keyword("Scale", "S")
            .keyword("Rotate", "R")
            .ghost(move |at| {
                let defaults = shown.new_references(|d| d.default_value.clone());
                vec![placed(&shown, at, s, r, defaults)]
            });
        match ed.ask_point(prompt)? {
            Answer::Value(at) => {
                return Ok(Some(Placement {
                    at,
                    scale,
                    rotation,
                    turned,
                }))
            }
            Answer::Keyword(k) if k == "Scale" => {
                let f = get_factor(ed, key!("Specify scale factor for XY axes"), scale.0)?;
                scale = (f, f);
            }
            Answer::Keyword(_) => {
                let asked = NumberOptions::new(key!("Specify rotation angle")).default(rotation);
                rotation = ed.get_angle(asked)?;
                turned = true;
            }
            Answer::Enter => return Ok(None),
        }
    }
}

/// The angle, shown by a rubber band from the insertion point and the block
/// turning with it; a typed angle works too.
fn ask_angle(
    ed: &Editor,
    block: &Arc<BlockDef>,
    placement: &Placement,
    level: f64,
    units: f64,
) -> Result<f64, Cancelled> {
    let (shown, at) = (block.clone(), placement.at);
    let s = (placement.scale.0 * units, placement.scale.1 * units);
    let asked = NumberOptions::new(key!("Specify rotation angle"))
        .default(level)
        .base(at)
        .ghost(move |pointer| {
            let r = (pointer.y - at.y).atan2(pointer.x - at.x);
            let defaults = shown.new_references(|d| d.default_value.clone());
            vec![placed(&shown, at, s, r, defaults)]
        });
    ed.get_angle(asked)
}
