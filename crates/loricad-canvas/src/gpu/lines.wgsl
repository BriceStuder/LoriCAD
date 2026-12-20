// The model tab's lines (see `scene.rs` and `lines.rs`). Each segment is one
// instance, drawn as a quad of four vertices that the vertex shader widens to
// the line's width in pixels, whatever the zoom. The fragment shader softens
// its long edges over one pixel (the anti-aliasing) and writes premultiplied
// colour, as egui blends.

struct View {
    // The camera's middle relative to the scene's origin, as two parts.
    center_hi: vec2<f32>,
    center_lo: vec2<f32>,
    // The canvas in physical pixels.
    viewport: vec2<f32>,
    // Physical pixels per drawing unit, and points per drawing unit.
    zoom: f32,
    zoom_points: f32,
    // The view's turn: its cosine and sine.
    turn: vec2<f32>,
    // Physical pixels per point.
    ppp: f32,
    // The width of a plain line in points; 0 draws every line at its weight.
    plain: f32,
    // The canvas's line colour (premultiplied, 0 to 1).
    foreground: vec4<f32>,
    // 1 when the target stores linear colour (an sRGB format).
    linear_target: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
};

@group(0) @binding(0) var<uniform> view: View;

struct Segment {
    @location(0) hi: vec2<f32>,
    @location(1) lo: vec2<f32>,
    @location(2) d: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) weight: f32,
    @location(5) size: f32,
    @location(6) pick: f32,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) across: f32,
    @location(2) half_line: f32,
};

// The soft edge each side of a line, in physical pixels.
const SOFT: f32 = 1.0;

// How strongly an object this many points across is drawn, as
// `insert_paint::strength`: full from 0.75, fainter down to 0.5, and below
// that only some objects (by `pick`), each at two thirds. 0 leaves it out.
fn strength(size_points: f32, pick: f32) -> f32 {
    if (size_points >= 0.75) {
        return 1.0;
    }
    if (size_points >= 0.5) {
        return size_points / 0.75;
    }
    if (pick < size_points / 0.5) {
        return 0.5 / 0.75;
    }
    return 0.0;
}

@vertex
fn vs(@builtin(vertex_index) corner: u32, s: Segment) -> Varyings {
    // The camera is taken off in two parts, so the result keeps the
    // precision a single f32 of the whole coordinate would lose.
    let rel = (s.hi - view.center_hi) + (s.lo - view.center_lo);
    let turn = mat2x2<f32>(view.turn.x, view.turn.y, -view.turn.y, view.turn.x);
    let pa = turn * rel * view.zoom;
    let pb = turn * (rel + s.d) * view.zoom;
    let d = pb - pa;
    let len = length(d);
    var dir = vec2<f32>(1.0, 0.0);
    if (len > 1e-4) {
        dir = d / len;
    }
    let normal = vec2<f32>(-dir.y, dir.x);
    var width = view.plain;
    if (width == 0.0) {
        width = s.weight;
    }
    let half_line = width * view.ppp * 0.5;
    let reach = half_line + SOFT;
    // Corners 0 and 2 are at the start, 1 and 3 at the end; 0 and 1 on one
    // side, 2 and 3 on the other.
    let along = f32(corner & 1u);
    let side = f32(corner >> 1u) * 2.0 - 1.0;
    let p = mix(pa, pb, along) + dir * (along * 2.0 - 1.0) * reach + normal * side * reach;
    var out: Varyings;
    out.position = vec4<f32>(p / (view.viewport * 0.5), 0.0, 1.0);
    out.across = side * reach;
    out.half_line = half_line;
    var color = s.color;
    if (color.a == 0.0) {
        color = view.foreground;
    } else {
        color = vec4<f32>(color.rgb * color.a, color.a);
    }
    let k = strength(s.size * view.zoom_points, s.pick);
    out.color = color * k;
    if (k == 0.0) {
        // Left out: a quad of no area.
        out.position = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    }
    return out;
}

@fragment
fn fs(v: Varyings) -> @location(0) vec4<f32> {
    // A line thinner than a pixel covers less of it: it fades as egui's do.
    let full = max(v.half_line, 0.5);
    let cover = clamp(full + 0.5 - abs(v.across), 0.0, 1.0) * min(v.half_line * 2.0, 1.0);
    var color = v.color * cover;
    if (view.linear_target == 1u) {
        let a = max(color.a, 1e-6);
        color = vec4<f32>(pow(color.rgb / a, vec3<f32>(2.2)) * a, color.a);
    }
    return color;
}
