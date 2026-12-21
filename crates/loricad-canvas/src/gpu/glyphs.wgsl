
// Text (`glyphs.rs`), appended to `lines.wgsl`. Each glyph shape is in one
// buffer once, in font units; each glyph of the drawing is an instance that
// places a shape: font units to the drawing by `across` and `up`, then the
// camera as for lines. An outline glyph is triangles; a stroke glyph is a
// capsule per straight piece of its centre lines, the round pen drawn here
// so it is never thinner than `MIN_PEN` points (`text_paint::MIN_PEN_PX`),
// unless the text is under `PICTURE_BELOW` points tall: the tiles draw that
// as a picture with the true pen, which comes out lighter, not bolder
// (`text_paint::PICTURE_BELOW_PX`).

const MIN_PEN: f32 = 1.1;
const PICTURE_BELOW: f32 = 12.0;

struct Placement {
    @location(3) hi: vec2<f32>,
    @location(4) lo: vec2<f32>,
    @location(5) across: vec2<f32>,
    @location(6) up: vec2<f32>,
    @location(7) color: vec4<f32>,
    @location(8) size: f32,
    @location(9) pick: f32,
    @location(10) order: u32,
    @location(11) pen: f32,
    @location(12) most_pen: f32,
};

struct PenVaryings {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    // The pixel from the piece's start, along it and across it.
    @location(1) local: vec2<f32>,
    @location(2) @interpolate(flat) length_half: vec2<f32>,
};

// A point `f` of a glyph placed by `p`, in pixels from the view's middle.
fn glyph_point(p: Placement, f: vec2<f32>) -> vec2<f32> {
    let rel = (p.hi - view.center_hi) + (p.lo - view.center_lo) + p.across * f.x + p.up * f.y;
    let turn = mat2x2<f32>(view.turn.x, view.turn.y, -view.turn.y, view.turn.x);
    return turn * rel * view.zoom;
}

// The glyph's colour, faded as small objects are, or the selection's; zero
// when it is left out (also while an editor is open on its text).
fn glyph_colour(p: Placement) -> vec4<f32> {
    if (is_hidden(p.order)) {
        return vec4<f32>(0.0);
    }
    if (is_selected(p.order)) {
        return view.selected;
    }
    return colour_of(p.color) * strength(p.size * view.zoom_points, p.pick);
}

@vertex
fn vs_glyph(@location(0) f: vec2<f32>, p: Placement) -> FillVaryings {
    var out: FillVaryings;
    let at = glyph_point(p, f);
    out.position = vec4<f32>(at / (view.viewport * 0.5), depth(p.order), 1.0);
    out.color = glyph_colour(p);
    if (out.color.a == 0.0) {
        out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    }
    return out;
}

@vertex
fn vs_pen(
    @builtin(vertex_index) i: u32,
    @location(0) a: vec2<f32>,
    @location(1) b: vec2<f32>,
    @location(2) weight: f32,
    p: Placement,
) -> PenVaryings {
    let pa = glyph_point(p, a);
    let pb = glyph_point(p, b);
    let pen = p.pen * view.zoom;
    var base = pen;
    if (p.size * view.zoom_points >= PICTURE_BELOW) {
        base = min(max(pen, MIN_PEN * view.ppp), max(p.most_pen * view.zoom, pen));
    }
    let half = base * weight * 0.5;
    let reach = half + SOFT;
    let d = pb - pa;
    let len = length(d);
    var dir = vec2<f32>(1.0, 0.0);
    if (len > 1e-6) {
        dir = d / len;
    }
    let normal = vec2<f32>(-dir.y, dir.x);
    // Six corners, two triangles: start and end, one side and the other.
    let corner = i % 6u;
    let end = select(0.0, 1.0, corner == 1u || corner == 2u || corner == 4u);
    let side = select(-1.0, 1.0, corner == 2u || corner == 4u || corner == 5u);
    let along = mix(-reach, len + reach, end);
    let across = side * reach;
    let at = pa + dir * along + normal * across;
    var out: PenVaryings;
    out.position = vec4<f32>(at / (view.viewport * 0.5), depth(p.order), 1.0);
    out.local = vec2<f32>(along, across);
    out.length_half = vec2<f32>(len, half);
    out.color = glyph_colour(p);
    if (out.color.a == 0.0) {
        out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    }
    return out;
}

@fragment
fn fs_pen(v: PenVaryings) -> @location(0) vec4<f32> {
    let len = v.length_half.x;
    let half = v.length_half.y;
    let off = vec2<f32>(v.local.x - clamp(v.local.x, 0.0, len), v.local.y);
    // A pixel's cover across the pen adds up to the pen's width, as the
    // tiles' filled outlines and pictures do (a line's edge, `shade`, is
    // softer and comes out bolder).
    let cover = clamp(half + 0.5 - length(off), 0.0, 1.0);
    if (cover <= 0.0) {
        discard;
    }
    return to_target(v.color * cover);
}
