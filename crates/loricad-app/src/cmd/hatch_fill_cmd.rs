//! HATCH's and HATCHEDIT's choice of fill: the Pattern option (a pattern
//! name, SOLID, USER or GRADIENT), and the options of a gradient fill: its
//! kind, angle, colours and whether it is centred, remembered as AutoCAD's
//! `GFNAME`, `GFANG`, `GFCLR1`, `GFCLR2`, `GFCLRSTATE`, `GFCLRLUM` and
//! `GFSHIFT` (`hatch_gradient.rs`).

use loricad_commands::{Cancelled, Editor, NumberOptions, Options, Wording};
use loricad_core::hatch::builtin;
use loricad_ui::key;

use crate::defaults::EditorDefaults;
use crate::hatch_gradient::{parse_rgb, rgb_text, KINDS};
use crate::hatch_memory::{FillChoice, Memory};

pub(crate) const PATTERN: &str = key!("Enter a pattern name, SOLID, USER, GRADIENT, or ? to list");
pub(crate) const GRADIENT_KIND: &str = key!("Enter a gradient kind");
// The colour prompts and options, which the Hatch Creation tab answers too.
pub(crate) const FIRST: &str = key!("Specify the first color");
pub(crate) const SECOND: &str = key!("Specify the second color");
pub(crate) const TINT: &str = key!("Specify the tint, from 0 dark to 1 light");
pub(crate) const ONE: &str = key!("One color");
pub(crate) const TWO: &str = key!("Two colors");

/// The keywords of a gradient fill (its angle shares the pattern's word).
pub(crate) fn gradient_keywords<T>(options: Options<T>) -> Options<T> {
    options
        .keyword("Gradient", "G")
        .keyword("Angle", "A")
        .keyword("Colors", "C")
        .keyword("Centered", "CE")
}

/// What a gradient fill's settings are, for the summary line.
pub(crate) fn gradient_summary(m: &Memory, kind: usize) -> Wording {
    let g = &m.gradient;
    let colors = if g.one_color {
        format!("{} {}={}", rgb_text(g.colors[0]), "tint", g.tint)
    } else {
        format!("{} / {}", rgb_text(g.colors[0]), rgb_text(g.colors[1]))
    };
    Wording::new(
        key!("Current hatch: %{name}   Angle=%{angle}   Colors=%{colors}   Centered=%{centered}   Island style=%{style}   Associative=%{associative}"),
        &[
            ("name", KINDS[kind.min(KINDS.len() - 1)].1),
            ("angle", &g.angle.to_degrees().to_string()),
            ("colors", &colors),
        ],
    )
    .part(
        "centered",
        Wording::plain(if g.centered { key!("Yes") } else { key!("No") }),
    )
}

/// The Pattern option: a name, SOLID, USER, GRADIENT (which asks the kind),
/// a gradient's gallery name (`GR_LINEAR`), or `?` to list them.
pub(crate) fn ask_pattern(ed: &Editor) -> Result<(), Cancelled> {
    loop {
        let typed = ed.get_string(
            Options::<String>::new(PATTERN).default(ed.defaults().hatch.get().name()),
        )?;
        let text = typed.trim();
        if text == "?" {
            let mut names: Vec<String> = builtin().names().map(str::to_owned).collect();
            names.extend(crate::hatch_memory::library_names(&ed.defaults().library));
            let gradients: Vec<&str> = KINDS.iter().map(|k| k.1).collect();
            ed.say(Wording::new(
                key!("Patterns: SOLID, USER, GRADIENT (%{gradients}), %{names}"),
                &[
                    ("names", &names.join(", ")),
                    ("gradients", &gradients.join(", ")),
                ],
            ));
            continue;
        }
        if ["g", "gradient"].contains(&text.to_ascii_lowercase().as_str()) {
            return ask_kind(ed);
        }
        let name = if text.eq_ignore_ascii_case("u") {
            "_USER"
        } else {
            text
        };
        match Memory::choice_named_in(name, &ed.defaults().library) {
            Some(choice) => {
                ed.defaults().hatch.change(|m| m.set_fill(choice));
                return Ok(());
            }
            None => ed.say(Wording::new(
                key!("Pattern \"%{name}\" not found. Enter ? to list."),
                &[("name", text)],
            )),
        }
    }
}

/// Makes a gradient the fill, of the kind chosen.
fn ask_kind(ed: &Editor) -> Result<(), Cancelled> {
    let current = ed.defaults().hatch.get().gradient.kind;
    // The words of `KINDS`, written out so the translations can be checked.
    let options = Options::<String>::new(GRADIENT_KIND)
        .keyword("Linear", "L")
        .keyword("Cylinder", "CY")
        .keyword("Inverted cylinder", "IC")
        .keyword("Spherical", "S")
        .keyword("Inverted spherical", "IS")
        .keyword("Hemispherical", "H")
        .keyword("Inverted hemispherical", "IH")
        .keyword("Curved", "CU")
        .keyword("Inverted curved", "ICU")
        .default(KINDS[current.min(KINDS.len() - 1)].2.to_owned());
    let answer = ed.get_keyword(options)?;
    let kind = KINDS.iter().position(|k| k.2 == answer).unwrap_or(0);
    ed.defaults()
        .hatch
        .change(|m| m.set_fill(FillChoice::Gradient(kind)));
    Ok(())
}

/// A colour typed for the gradient, asked again until it is one.
fn ask_color(ed: &Editor, message: &str, current: [u8; 3]) -> Result<[u8; 3], Cancelled> {
    loop {
        let typed = ed.get_string(Options::<String>::new(message).default(rgb_text(current)))?;
        match parse_rgb(&typed) {
            Some(rgb) => return Ok(rgb),
            None => ed.say(key!(
                "Requires a color: a name, an index from 1 to 255, or R,G,B."
            )),
        }
    }
}

fn ask_colors(ed: &Editor) -> Result<(), Cancelled> {
    let g = ed.defaults().hatch.get().gradient;
    let answer = ed.get_keyword(
        Options::<String>::new(key!("Gradient colors"))
            .keyword(ONE, "O")
            .keyword(TWO, "T")
            .default(if g.one_color { ONE } else { TWO }.to_owned()),
    )?;
    let first = ask_color(ed, FIRST, g.colors[0])?;
    if answer == ONE {
        let tint = loop {
            let tint = ed.get_number(NumberOptions::new(TINT).default(g.tint))?;
            if (0.0..=1.0).contains(&tint) {
                break tint;
            }
            ed.say(key!("Requires a number from 0 to 1."));
        };
        ed.defaults().hatch.change(|m| {
            (m.gradient.one_color, m.gradient.tint) = (true, tint);
            m.gradient.colors[0] = first;
        });
    } else {
        let second = ask_color(ed, SECOND, g.colors[1])?;
        ed.defaults().hatch.change(|m| {
            m.gradient.one_color = false;
            m.gradient.colors = [first, second];
        });
    }
    Ok(())
}

/// Carries out a gradient fill's option; false for a keyword that is not
/// one (the pattern's own options).
pub(crate) fn adjust_gradient(ed: &Editor, keyword: &str) -> Result<bool, Cancelled> {
    match keyword {
        "Gradient" => ask_kind(ed)?,
        "Angle" => {
            // Counted from the coordinate system's X axis, as AutoCAD's GFANG.
            let angle = ed.get_angle(
                NumberOptions::new(crate::hatch_cmd::ANGLE)
                    .default(ed.defaults().hatch.get().gradient.angle)
                    .turn(),
            )?;
            ed.defaults().hatch.change(|m| m.gradient.angle = angle);
        }
        "Colors" => ask_colors(ed)?,
        "Centered" => {
            let answer = ed.get_keyword(
                Options::<String>::new(key!("Center the gradient"))
                    .keyword("Yes", "Y")
                    .keyword("No", "N")
                    .default(
                        if ed.defaults().hatch.get().gradient.centered {
                            "Yes"
                        } else {
                            "No"
                        }
                        .to_owned(),
                    ),
            )?;
            ed.defaults()
                .hatch
                .change(|m| m.gradient.centered = answer == "Yes");
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// GRADIENT: HATCH with a gradient fill, of the kind last used.
pub fn gradient_objects(ed: &mut Editor) -> Result<(), Cancelled> {
    ed.defaults().hatch.change(|m| {
        if !matches!(m.fill, FillChoice::Gradient(_)) {
            m.set_fill(FillChoice::Gradient(m.gradient.kind));
        }
    });
    crate::hatch_cmd::hatch_objects(ed)
}
