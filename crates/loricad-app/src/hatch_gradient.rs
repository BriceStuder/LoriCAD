//! What HATCH remembers for a gradient fill, as AutoCAD's `GFNAME`, `GFANG`,
//! `GFCLR1`, `GFCLR2`, `GFCLRSTATE`, `GFCLRLUM` and `GFSHIFT`: saved with the
//! user's settings, not in the drawing. The kind chosen is also the fill
//! while a gradient is the fill (`HPNAME` then reads `GR_LINEAR` and so on,
//! the names of AutoCAD's gradient gallery).

use loricad_commands::{Kind, SysVar, Value};
use loricad_core::aci::aci_rgb;
use loricad_core::hatch::{tinted, HatchGradient};
use loricad_core::Color;
use loricad_ui::key;

use crate::colour_ui::{names, Pick};
use crate::hatch_memory::FillChoice;
use crate::state::AppState;

/// The nine kinds, in `GFNAME` order (1 to 9): the name a file stores, the
/// name `HPNAME` and the gallery give, and the option's word.
pub const KINDS: [(&str, &str, &str); 9] = [
    ("LINEAR", "GR_LINEAR", key!("Linear")),
    ("CYLINDER", "GR_CYLIN", key!("Cylinder")),
    ("INVCYLINDER", "GR_INVCYL", key!("Inverted cylinder")),
    ("SPHERICAL", "GR_SPHER", key!("Spherical")),
    ("INVSPHERICAL", "GR_INVSPH", key!("Inverted spherical")),
    ("HEMISPHERICAL", "GR_HEMISP", key!("Hemispherical")),
    (
        "INVHEMISPHERICAL",
        "GR_INVHEM",
        key!("Inverted hemispherical"),
    ),
    ("CURVED", "GR_CURVED", key!("Curved")),
    ("INVCURVED", "GR_INVCUR", key!("Inverted curved")),
];

/// The kind (an index into [`KINDS`]) a name means: a file's name, the
/// gallery's, or the option's word, in any case.
pub fn kind_named(name: &str) -> Option<usize> {
    let name = name.trim();
    KINDS.iter().position(|(file, gallery, word)| {
        [file, gallery, word]
            .iter()
            .any(|n| n.eq_ignore_ascii_case(name))
    })
}

/// The kind of a hatch's gradient; an unknown name reads as linear.
pub fn kind_of(g: &HatchGradient) -> usize {
    kind_named(&g.name).unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct GradientMemory {
    /// An index into [`KINDS`] (`GFNAME` less one).
    pub kind: usize,
    /// Radians, from the X axis of the coordinate system in force (`GFANG`).
    pub angle: f64,
    /// `GFCLR1` and `GFCLR2`.
    pub colors: [[u8; 3]; 2],
    /// One colour blended toward black or white by `tint` (`GFCLRSTATE` 0)
    /// instead of two colours.
    pub one_color: bool,
    /// 0 dark to 1 light (`GFCLRLUM`).
    pub tint: f64,
    /// Symmetrical, or shifted up and to the left (`GFSHIFT` 0 or 1).
    pub centered: bool,
}

impl Default for GradientMemory {
    fn default() -> Self {
        Self {
            kind: 0,
            angle: 0.0,
            colors: [[0, 0, 255], [255, 255, 0]],
            one_color: false,
            tint: 1.0,
            centered: true,
        }
    }
}

impl GradientMemory {
    /// The gradient of a new hatch, turned by `angle` (in the world).
    pub fn gradient(&self, angle: f64) -> HatchGradient {
        let [first, second] = self.colors;
        let last = if self.one_color {
            tinted(first, self.tint)
        } else {
            second
        };
        HatchGradient {
            name: KINDS[self.kind.min(KINDS.len() - 1)].0.to_owned(),
            angle,
            shift: if self.centered { 0.0 } else { 1.0 },
            one_color: self.one_color,
            tint: self.tint,
            colors: vec![(0.0, first), (1.0, last)],
        }
    }

    /// The settings `g` was made with (its angle in the world).
    pub fn of(g: &HatchGradient) -> Self {
        let first = g.colors.first().map_or([0, 0, 255], |c| c.1);
        let last = g.colors.last().map_or(first, |c| c.1);
        Self {
            kind: kind_of(g),
            angle: g.angle,
            colors: [first, if g.one_color { first } else { last }],
            one_color: g.one_color,
            tint: g.tint,
            centered: g.shift == 0.0,
        }
    }
}

/// A colour as `GFCLR1` shows it: "RGB 000,000,255".
pub fn rgb_text([r, g, b]: [u8; 3]) -> String {
    format!("RGB {r:03},{g:03},{b:03}")
}

/// A colour typed for a gradient: a name, an index (1 to 255), "R,G,B",
/// "#RRGGBB" or `GFCLR1`'s own "RGB R,G,B". The foreground is index 7's.
pub fn parse_rgb(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    let text = match text.get(..4) {
        Some(head) if head.eq_ignore_ascii_case("rgb ") => &text[4..],
        _ => text,
    };
    match names::parse(text, false)? {
        Pick::Color(c) => Some(color_rgb(c)),
        _ => None,
    }
}

/// The colour `c` as a gradient takes it: the foreground is index 7's.
pub fn color_rgb(c: Color) -> [u8; 3] {
    match c {
        Color::Rgb(r, g, b) => [r, g, b],
        Color::Foreground => {
            let (r, g, b) = aci_rgb(7);
            [r, g, b]
        }
    }
}

/// A colour as a value of the panel: `0xRRGGBB`.
pub fn packed([r, g, b]: [u8; 3]) -> f64 {
    f64::from(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}

/// The colour of a packed value, `None` past 24 bits.
pub fn unpacked(value: f64) -> Option<[u8; 3]> {
    (value.is_finite() && (0.0..=f64::from(0xFF_FFFF)).contains(&value.round())).then(|| {
        let v = value.round() as u32;
        [(v >> 16) as u8, (v >> 8) as u8, v as u8]
    })
}

const KEYS: [&str; 7] = [
    "hatch_gradient_kind",
    "hatch_gradient_angle",
    "hatch_gradient_color1",
    "hatch_gradient_color2",
    "hatch_gradient_one_color",
    "hatch_gradient_tint",
    "hatch_gradient_centered",
];

/// Take the saved settings, keeping the default for anything missing or not
/// a sensible value.
pub fn load(storage: &dyn eframe::Storage) -> GradientMemory {
    let mut m = GradientMemory::default();
    let text = |key: &str| storage.get_string(key);
    let real = |key: &str| {
        text(key)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    if let Some(kind) = text(KEYS[0]).and_then(|k| kind_named(&k)) {
        m.kind = kind;
    }
    if let Some(a) = real(KEYS[1]) {
        m.angle = a;
    }
    for (i, key) in [KEYS[2], KEYS[3]].iter().enumerate() {
        if let Some(c) = text(key).and_then(|c| parse_rgb(&c)) {
            m.colors[i] = c;
        }
    }
    if let Some(on) = real(KEYS[4]) {
        m.one_color = on != 0.0;
    }
    if let Some(t) = real(KEYS[5]).filter(|t| (0.0..=1.0).contains(t)) {
        m.tint = t;
    }
    if let Some(on) = real(KEYS[6]) {
        m.centered = on != 0.0;
    }
    m
}

/// Write the settings for the next run.
pub fn save(m: &GradientMemory, storage: &mut dyn eframe::Storage) {
    let values = [
        KINDS[m.kind.min(KINDS.len() - 1)].0.to_owned(),
        m.angle.to_string(),
        rgb_text(m.colors[0]),
        rgb_text(m.colors[1]),
        i64::from(m.one_color).to_string(),
        m.tint.to_string(),
        i64::from(m.centered).to_string(),
    ];
    for (key, value) in KEYS.iter().zip(values) {
        storage.set_string(key, value);
    }
}

fn real(value: Value) -> f64 {
    match value {
        Value::Real(n) => n,
        Value::Int(n) => n as f64,
        Value::Text(_) => 0.0,
    }
}

/// Changes the remembered gradient, and the fill's kind with `GFNAME` when
/// a gradient is the fill.
fn change(st: &AppState, f: impl FnOnce(&mut GradientMemory)) {
    st.defaults().hatch.change(|m| {
        f(&mut m.gradient);
        if let FillChoice::Gradient(kind) = &mut m.fill {
            *kind = m.gradient.kind;
        }
    });
}

fn colour_variable(name: &'static str, description: &'static str, i: usize) -> SysVar<AppState> {
    SysVar {
        name,
        description,
        kind: Kind::Text,
        read_only: false,
        get: match i {
            0 => |st| Value::Text(rgb_text(st.defaults().hatch.get().gradient.colors[0])),
            _ => |st| Value::Text(rgb_text(st.defaults().hatch.get().gradient.colors[1])),
        },
        set: match i {
            0 => |st, v| {
                let rgb = colour_value(&v).ok_or("Not a colour: a name, an index or R,G,B.")?;
                change(st, |g| g.colors[0] = rgb);
                Ok(())
            },
            _ => |st, v| {
                let rgb = colour_value(&v).ok_or("Not a colour: a name, an index or R,G,B.")?;
                change(st, |g| g.colors[1] = rgb);
                Ok(())
            },
        },
    }
}

/// The colour a variable is set to.
fn colour_value(v: &Value) -> Option<[u8; 3]> {
    let text = match v {
        Value::Text(text) => text.clone(),
        Value::Int(n) => n.to_string(),
        Value::Real(n) => n.to_string(),
    };
    parse_rgb(&text)
}

/// `GFNAME`, `GFANG`, `GFCLR1`, `GFCLR2`, `GFCLRSTATE`, `GFCLRLUM` and
/// `GFSHIFT`.
pub fn variables() -> Vec<SysVar<AppState>> {
    vec![
        SysVar::int(
            "GFNAME",
            key!("Gradient kind: 1 linear, 2 cylinder, 3 inverted cylinder, 4 spherical, 5 inverted spherical, 6 hemispherical, 7 inverted hemispherical, 8 curved, 9 inverted curved"),
            (1, 9),
            |st| Value::Int(st.defaults().hatch.get().gradient.kind as i64 + 1),
            |st, v| {
                let kind = (real(v) as usize).clamp(1, KINDS.len()) - 1;
                change(st, |g| g.kind = kind);
                Ok(())
            },
        ),
        SysVar::real(
            "GFANG",
            key!("Gradient angle, in degrees"),
            (-360.0, 360.0),
            |st| Value::Real(st.defaults().hatch.get().gradient.angle.to_degrees()),
            |st, v| {
                change(st, |g| g.angle = real(v).to_radians());
                Ok(())
            },
        ),
        colour_variable("GFCLR1", key!("First gradient colour"), 0),
        colour_variable("GFCLR2", key!("Second gradient colour"), 1),
        SysVar::int(
            "GFCLRSTATE",
            key!("Gradient colours: 0 one colour, 1 two colours"),
            (0, 1),
            |st| Value::Int(i64::from(!st.defaults().hatch.get().gradient.one_color)),
            |st, v| {
                change(st, |g| g.one_color = real(v) == 0.0);
                Ok(())
            },
        ),
        SysVar::real(
            "GFCLRLUM",
            key!("Tint of a one-colour gradient: 0 dark to 1 light"),
            (0.0, 1.0),
            |st| Value::Real(st.defaults().hatch.get().gradient.tint),
            |st, v| {
                change(st, |g| g.tint = real(v));
                Ok(())
            },
        ),
        SysVar::int(
            "GFSHIFT",
            key!("Gradient position: 0 centred, 1 shifted up and to the left"),
            (0, 1),
            |st| Value::Int(i64::from(!st.defaults().hatch.get().gradient.centered)),
            |st, v| {
                change(st, |g| g.centered = real(v) == 0.0);
                Ok(())
            },
        ),
    ]
}

#[cfg(test)]
#[path = "hatch_gradient_tests.rs"]
mod tests;
