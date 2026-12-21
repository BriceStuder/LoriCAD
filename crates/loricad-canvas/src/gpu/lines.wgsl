// The model tab's lines (see `scene.rs` and `lines.rs`). Each segment is one
// instance, drawn as a quad of four vertices that the vertex shader widens to
// the line's width in pixels, whatever the zoom. The fragment shader softens
// its long edges over one pixel (the anti-aliasing) and writes premultiplied
// colour, as egui blends. A dashed segment (`vs_dashed`, `fs_dashed`; see
// `dashes.rs`) also carries how far along its path it starts and how its
// pattern lies there, and its pixels are kept or left out by the pattern.
// A fill (`vs_fill`, `fs_fill`; see `fills.rs`) is plain triangles. Each
// carries its object's place in the drawing order, made into depth: fills
// write it and hide whatever comes before them, lines only test it, so a
// line's soft edge still blends over the fill under it. The selection is a
// bit for each place in the drawing order (`marks`): its segments are drawn
// again over everything, a glow and then a brighter line (`vs_glow`,
// `vs_lit` and their dashed kin), and its text in the selection's colour.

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
    // How many places in the drawing order the scene gave out.
    orders: u32,
    // The places in the drawing order of the object an editor is open on,
    // which is not drawn: from the first, up to the second.
    hidden: vec2<u32>,
    // The canvas's background colour (premultiplied, 0 to 1), for masks.
    background: vec4<f32>,
    // How wide the glow under a selected line is, in points
    // (`HIGHLIGHT_WIDTH`).
    glow: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
    // The selection's line and glow colours (premultiplied, 0 to 1).
    selected: vec4<f32>,
    selected_glow: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;

// A vertex left out: off the clip space, so its triangles have no area.
const LEFT_OUT: vec4<f32> = vec4<f32>(2.0, 2.0, 0.0, 1.0);

// The scene's linetypes (`dashes::Patterns`): four rows each, the first its
// count of elements and its length, then the elements as in DXF (a dash
// above zero, a gap below, a dot zero).
struct PatternTable {
    rows: array<vec4<f32>, 512>,
};

@group(1) @binding(0) var<uniform> patterns: PatternTable;

struct Segment {
    @location(0) hi: vec2<f32>,
    @location(1) lo: vec2<f32>,
    @location(2) d: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) weight: f32,
    @location(5) size: f32,
    @location(6) pick: f32,
    @location(7) order: u32,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) across: f32,
    @location(2) half_line: f32,
    // The pixel's distance along the segment from its start, and the
    // segment's length, in pixels, for the soft ends.
    @location(3) from_start: f32,
    @location(4) @interpolate(flat) length_px: f32,
};

struct DashedSegment {
    @location(0) hi: vec2<f32>,
    @location(1) lo: vec2<f32>,
    @location(2) d: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) weight: f32,
    @location(5) size: f32,
    @location(6) pick: f32,
    @location(7) order: u32,
    @location(8) dist: f32,
    // Where the pattern starts and the solid ends stop, the scale of every
    // element and the further stretch of every gap (`dashes::Fit`).
    @location(9) lo_hi: vec2<f32>,
    @location(10) scale_stretch: vec2<f32>,
    @location(11) pattern: u32,
};

struct FillVertex {
    @location(0) hi: vec2<f32>,
    @location(1) lo: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) size: f32,
    @location(4) pick: f32,
    @location(5) order: u32,
    // 1 when it takes the selection's colour while selected (`fills.rs`).
    @location(6) lit: u32,
};

struct FillVaryings {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

struct DashedVaryings {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) across: f32,
    @location(2) half_line: f32,
    // How far along the path, in drawing units.
    @location(3) along: f32,
    @location(4) @interpolate(flat) fit: vec4<f32>,
    @location(5) @interpolate(flat) pattern: u32,
    @location(6) from_start: f32,
    @location(7) @interpolate(flat) length_px: f32,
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
    return place(corner, s);
}

@vertex
fn vs_dashed(@builtin(vertex_index) corner: u32, s: DashedSegment) -> DashedVaryings {
    return dashed(corner, s, place(corner, solid(s)));
}

fn solid(s: DashedSegment) -> Segment {
    return Segment(s.hi, s.lo, s.d, s.color, s.weight, s.size, s.pick, s.order);
}

// A dashed segment placed as `v`, with how far along its path it is.
fn dashed(corner: u32, s: DashedSegment, v: Varyings) -> DashedVaryings {
    var out: DashedVaryings;
    out.position = v.position;
    out.color = v.color;
    out.across = v.across;
    out.half_line = v.half_line;
    out.from_start = v.from_start;
    out.length_px = v.length_px;
    // The quad reaches past each end by as much as it does to the side.
    let along = f32(corner & 1u);
    let reach = (v.half_line + SOFT) / view.zoom;
    out.along = s.dist + along * length(s.d) + (along * 2.0 - 1.0) * reach;
    out.fit = vec4<f32>(s.lo_hi, s.scale_stretch);
    out.pattern = s.pattern;
    return out;
}

@vertex
fn vs_fill(v: FillVertex) -> FillVaryings {
    var out: FillVaryings;
    let p = turned(v.hi, v.lo) * view.zoom;
    out.position = vec4<f32>(p / (view.viewport * 0.5), depth(v.order), 1.0);
    var color = colour_of(v.color);
    if (v.color.a == 0.0 && any(v.color.rgb > vec3<f32>(0.0))) {
        color = view.background;
    }
    var k = strength(v.size * view.zoom_points, v.pick);
    if (is_selected(v.order)) {
        k = 1.0;
        if (v.lit == 1u) {
            color = view.selected;
        }
    }
    if (is_hidden(v.order)) {
        k = 0.0;
    }
    out.color = color * k;
    if (k == 0.0) {
        out.position = LEFT_OUT;
    }
    return out;
}

@fragment
fn fs_fill(v: FillVaryings) -> @location(0) vec4<f32> {
    return to_target(v.color);
}

// The whole clip rectangle at the far end of the depth, drawn before a
// view's fills (no colour is written), so a view drawn earlier in the same
// pass cannot hide this one's.
@vertex
fn vs_reset(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    return vec4<f32>(corner, 1.0, 1.0);
}

@fragment
fn fs_reset() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

// The depth of the place `order` in the drawing order: later is nearer, so
// it hides what is drawn before it.
fn depth(order: u32) -> f32 {
    return 1.0 - f32(order + 1u) / f32(view.orders + 2u);
}

// A point relative to the camera, turned with the view, in drawing units.
// The camera is taken off in two parts, so the result keeps the precision a
// single f32 of the whole coordinate would lose.
fn turned(hi: vec2<f32>, lo: vec2<f32>) -> vec2<f32> {
    let rel = (hi - view.center_hi) + (lo - view.center_lo);
    let turn = mat2x2<f32>(view.turn.x, view.turn.y, -view.turn.y, view.turn.x);
    return turn * rel;
}

// A colour as stored (all zero for the foreground), premultiplied.
fn colour_of(c: vec4<f32>) -> vec4<f32> {
    if (c.a == 0.0) {
        return view.foreground;
    }
    return vec4<f32>(c.rgb * c.a, c.a);
}

// The width a segment's line is drawn at, in points: all alike, or by its
// lineweight.
fn line_width(s: Segment) -> f32 {
    if (view.plain == 0.0) {
        return s.weight;
    }
    return view.plain;
}

// A segment as the drawing shows it: faded when small (in full while
// selected), left out while its object is edited, and a text's frame or a
// fill's outline only in the highlight.
fn place(corner: u32, s: Segment) -> Varyings {
    var out = quad(corner, s, line_width(s));
    var k = strength(s.size * view.zoom_points, s.pick);
    if (is_selected(s.order)) {
        k = 1.0;
    }
    if (s.weight < 0.0 || is_hidden(s.order)) {
        k = 0.0;
    }
    out.color = colour_of(s.color) * k;
    if (k == 0.0) {
        out.position = LEFT_OUT;
    }
    return out;
}

// The quad of a segment `width` points wide, with no colour yet.
fn quad(corner: u32, s: Segment, width: f32) -> Varyings {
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
    let half_line = width * view.ppp * 0.5;
    let reach = half_line + SOFT;
    // Corners 0 and 2 are at the start, 1 and 3 at the end; 0 and 1 on one
    // side, 2 and 3 on the other.
    let along = f32(corner & 1u);
    let side = f32(corner >> 1u) * 2.0 - 1.0;
    let p = mix(pa, pb, along) + dir * (along * 2.0 - 1.0) * reach + normal * side * reach;
    var out: Varyings;
    out.position = vec4<f32>(p / (view.viewport * 0.5), depth(s.order), 1.0);
    out.across = side * reach;
    out.half_line = half_line;
    out.from_start = mix(-reach, len + reach, along);
    out.length_px = len;
    out.color = vec4<f32>(0.0);
    return out;
}

@fragment
fn fs(v: Varyings) -> @location(0) vec4<f32> {
    let beyond = max(-v.from_start, v.from_start - v.length_px);
    return shade(v.color, vec2<f32>(v.across, beyond), v.half_line, 1.0);
}

@fragment
fn fs_dashed(v: DashedVaryings) -> @location(0) vec4<f32> {
    let kept = dashes(v.along, v.across, v.half_line, v.fit, v.pattern);
    let beyond = max(-v.from_start, v.from_start - v.length_px);
    return shade(v.color, vec2<f32>(v.across, beyond), v.half_line, kept);
}

// The colour of a pixel `off.x` from the middle of a line and `off.y` past
// its nearer end, `kept` of it by its pattern. An end is square, reaching
// half the line's width past its point (where a next segment turns, that
// fills the corner), and soft as the sides are.
fn shade(color_in: vec4<f32>, off: vec2<f32>, half_line: f32, kept: f32) -> vec4<f32> {
    // A line thinner than a pixel covers less of it: it fades as egui's do.
    let full = max(half_line, 0.5);
    let side = clamp(full + 0.5 - abs(off.x), 0.0, 1.0);
    let end = clamp(full + 0.5 - off.y, 0.0, 1.0);
    let cover = side * end * min(half_line * 2.0, 1.0);
    return to_target(color_in * cover * kept);
}

// A premultiplied colour as the target stores it.
fn to_target(color: vec4<f32>) -> vec4<f32> {
    if (view.linear_target == 1u) {
        let a = max(color.a, 1e-6);
        return vec4<f32>(pow(color.rgb / a, vec3<f32>(2.2)) * a, color.a);
    }
    return color;
}

fn element(base: u32, i: u32) -> f32 {
    return patterns.rows[base + 1u + i / 4u][i % 4u];
}

// How much of the pixel `along` the path and `across` it the pattern keeps:
// 1 on a dash or a dot, 0 in a gap, between at their ends. A repeat shorter
// than 6 points is drawn solid, as the tiles do (`dash_paint::MIN_REPEAT_PX`).
fn dashes(along: f32, across: f32, half_line: f32, fit: vec4<f32>, pattern: u32) -> f32 {
    let base = pattern * 4u;
    let head = patterns.rows[base];
    let count = u32(head.x);
    let scale = fit.z;
    let stretch = fit.w;
    if (head.y * scale * view.zoom_points < 6.0) {
        return 1.0;
    }
    let lo = fit.x;
    if (lo >= 0.0 && (along < lo || along >= fit.y)) {
        return 1.0;
    }
    var repeat = 0.0;
    for (var i = 0u; i < count; i++) {
        let e = element(base, i);
        repeat += abs(e) * scale * select(1.0, stretch, e < 0.0);
    }
    let start = along - max(lo, 0.0);
    let u = start - repeat * floor(start / repeat);
    let px = view.zoom;
    let dot = max(half_line, 0.75 * view.ppp);
    var kept = 0.0;
    var at = 0.0;
    for (var i = 0u; i < count; i++) {
        let e = element(base, i);
        if (e > 0.0) {
            let end = at + e * scale;
            // The dash, and its copies a repeat either side.
            for (var k = -1.0; k <= 1.0; k += 1.0) {
                let w = u - k * repeat;
                let inside = min(w - at, end - w) * px;
                kept = max(kept, clamp(inside + 0.5, 0.0, 1.0));
            }
            at = end;
        } else if (e < 0.0) {
            at += -e * scale * stretch;
        } else {
            let off = abs(u - at);
            let gap = min(off, repeat - off) * px;
            kept = max(kept, clamp(dot + 0.5 - length(vec2<f32>(gap, across)), 0.0, 1.0));
        }
    }
    return kept;
}
