
// The selection (`marks.rs`), appended to `lines.wgsl` with the text: which
// places in the drawing order are selected, and the highlight that draws
// their segments again over the whole drawing, a glow and then a brighter
// line, as the tiles draw a selection (`entity_paint`).

// A bit for each place in the drawing order, 32 to a texel and
// `MARK_WIDTH` texels to a row.
@group(0) @binding(1) var marks: texture_2d<u32>;

const MARK_WIDTH: u32 = 1024u;

// The width of a plain line in points (`entity_paint::PLAIN_LINE_PX`).
const PLAIN_LINE: f32 = 1.5;

// The weights that mark a text's frame and a fill's outline (`scene::FRAME`,
// `scene::OUTLINE`): drawn only while selected. Any weight below zero is one
// of these.
const FRAME: f32 = -1.0;
const OUTLINE: f32 = -2.0;

fn is_selected(order: u32) -> bool {
    let word = order / 32u;
    let row = word / MARK_WIDTH;
    if (row >= textureDimensions(marks).y) {
        return false;
    }
    let bits = textureLoad(marks, vec2<u32>(word % MARK_WIDTH, row), 0).x;
    return ((bits >> (order % 32u)) & 1u) != 0u;
}

fn is_hidden(order: u32) -> bool {
    return order >= view.hidden.x && order < view.hidden.y;
}

// The selection's glow and its lines, drawn over the whole drawing as the
// tiles draw them (`entity_paint`); every other segment is left out.
@vertex
fn vs_glow(@builtin(vertex_index) corner: u32, s: Segment) -> Varyings {
    return highlight(corner, s, false);
}

@vertex
fn vs_lit(@builtin(vertex_index) corner: u32, s: Segment) -> Varyings {
    return highlight(corner, s, true);
}

@vertex
fn vs_dashed_glow(@builtin(vertex_index) corner: u32, s: DashedSegment) -> DashedVaryings {
    return dashed(corner, s, highlight(corner, solid(s), false));
}

@vertex
fn vs_dashed_lit(@builtin(vertex_index) corner: u32, s: DashedSegment) -> DashedVaryings {
    return dashed(corner, s, highlight(corner, solid(s), true));
}

// A selected segment's glow (wider for a heavier line) or its line (no
// thinner than 2 points), in the selection's colours; a text's frame is a
// line of 1 point with no glow.
fn highlight(corner: u32, s: Segment, lit: bool) -> Varyings {
    var width = 0.0;
    var color = view.selected;
    // A fill's outline is highlighted as a plain line.
    let own = select(line_width(s), PLAIN_LINE, s.weight == OUTLINE);
    if (s.weight == FRAME) {
        width = select(0.0, 1.0, lit);
    } else if (lit) {
        width = max(2.0, own);
    } else {
        width = view.glow + max(own - PLAIN_LINE, 0.0);
        color = view.selected_glow;
    }
    var out = quad(corner, s, width);
    out.color = color;
    // The glow is nearest of all and writes the depth, so where the
    // segments of a path overlap a pixel takes it once.
    out.position.z = 0.0;
    if (width == 0.0 || !is_selected(s.order) || is_hidden(s.order)) {
        out.position = LEFT_OUT;
    }
    return out;
}
