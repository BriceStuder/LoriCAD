//! The shader run for real, offscreen, where the machine has graphics (CI's
//! Linux containers have software Vulkan or OpenGL, Windows has WARP): lines
//! land where the camera puts them, turn with the view, and the tiniest
//! objects are left out, a linetype cuts a line into its dashes, and fills
//! hide what is drawn before them. Without an adapter a test says so and
//! passes.

use std::sync::Arc;

use egui_wgpu::wgpu;

use super::*;
use crate::gpu::dashes::DashSeg;
use crate::gpu::fills::FillVertex;
use crate::gpu::scene::Seg;

const SIDE: u32 = 64;

/// A device, or none on a machine without graphics.
fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    // Never Vulkan and OpenGL together: that crashes some Windows drivers
    // (see `loricad-app/src/renderer.rs`).
    let fallback = match cfg!(target_os = "windows") {
        true => wgpu::Backends::DX12,
        false => wgpu::Backends::PRIMARY | wgpu::Backends::GL,
    };
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::from_env().unwrap_or(fallback);
    let instance = wgpu::Instance::new(desc);
    let options = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    };
    let adapter = pollster::block_on(instance.request_adapter(&options)).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
}

/// A plain red segment from `a` to `b` (drawing units about the origin).
fn seg(a: [f32; 2], b: [f32; 2], size: f32, pick: f32) -> Seg {
    Seg {
        hi: a,
        lo: [0.0; 2],
        d: [b[0] - a[0], b[1] - a[1]],
        rgba: [255, 0, 0, 255],
        weight: 1.5,
        size,
        pick,
        order: 0,
    }
}

/// The view of a 64-pixel canvas showing 256 units across, turned by `twist`.
fn view(twist: f32) -> ViewUniform {
    ViewUniform {
        viewport: [SIDE as f32; 2],
        zoom: 0.25,
        zoom_points: 0.25,
        turn: [twist.cos(), twist.sin()],
        ppp: 1.0,
        plain: 1.5,
        foreground: [1.0; 4],
        ..Default::default()
    }
}

/// The red channel of each pixel after drawing `segs` through `uniform`,
/// row by row from the top; none without graphics.
fn draw(segs: &[Seg], uniform: ViewUniform) -> Option<Vec<u8>> {
    render(Input::Plain(segs), uniform)
}

/// What is drawn: plain segments, or dashed ones with a table of patterns,
/// or fills and plain segments.
enum Input<'a> {
    Plain(&'a [Seg]),
    Dashed(&'a [DashSeg], &'a [[f32; 4]]),
    Filled(&'a [FillVertex], &'a [Seg]),
    /// The text of a scene.
    Text(&'a crate::gpu::glyphs::Text),
}

/// All of a buffer as one run.
fn whole<S: bytemuck::Pod>(device: &wgpu::Device, items: &[S]) -> Runs {
    let count = items.len() as u32;
    let buffer = upload(device, items).map(Arc::new);
    buffer.map_or_else(Vec::new, |b| vec![(b, std::iter::once(0..count).collect())])
}

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

fn texture(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// Drawn through `Draw` as the view draws, into a target with a depth
/// buffer cleared to the far end, as egui's pass has it.
fn render(input: Input<'_>, uniform: ViewUniform) -> Option<Vec<u8>> {
    render_marked(input, uniform, &[])
}

/// As `render`, with the selection's `marks` (`marks::marks`; none: no
/// highlight).
fn render_marked(input: Input<'_>, uniform: ViewUniform, marks: &[u32]) -> Option<Vec<u8>> {
    let Some((device, queue)) = device() else {
        eprintln!("no graphics adapter here: the GPU drawing is not tried");
        return None;
    };
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let pipeline = Arc::new(Pipeline::new(&device, format, 1, Some(DEPTH)));
    let binding = Arc::new(pipeline.view_binding(&device, 1));
    binding.mark(&queue, marks);
    queue.write_buffer(&binding.buffer, 0, bytemuck::bytes_of(&uniform));
    let (fills, parts, dashed) = match input {
        Input::Plain(segs) => (Vec::new(), whole(&device, segs), None),
        Input::Dashed(segs, rows) => {
            let patterns = Arc::new(pipeline.patterns(&device, rows));
            (
                Vec::new(),
                Vec::new(),
                Some((whole(&device, segs), patterns)),
            )
        }
        Input::Filled(verts, segs) => (whole(&device, verts), whole(&device, segs), None),
        Input::Text(_) => (Vec::new(), Vec::new(), None),
    };
    let text = match input {
        Input::Text(t) => upload(&device, &t.placements).map(|placements| TextDraw {
            outlines: upload(&device, &t.outlines).map(Arc::new),
            pens: upload(&device, &t.pens).map(Arc::new),
            placements: Arc::new(placements),
            runs: Arc::new(t.runs.clone()),
        }),
        _ => None,
    };
    let draw = Draw {
        pipeline,
        binding,
        fills,
        parts,
        dashed,
        text,
        highlight: !marks.is_empty(),
        view: uniform,
    };
    let target = texture(&device, format);
    let depth = texture(&device, DEPTH);
    let depth_view = depth.create_view(&Default::default());
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(SIDE * SIDE * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let texture_view = target.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &texture_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        draw.record(&mut pass);
    }
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &read,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIDE * 4),
                rows_per_image: None,
            },
        },
        target.size(),
    );
    queue.submit([encoder.finish()]);
    read.map_async(wgpu::MapMode::Read, .., |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
    let bytes = read.get_mapped_range(..).ok()?;
    Some(bytes.chunks(4).map(|px| px[0]).collect())
}

fn at(red: &[u8], x: u32, y: u32) -> u8 {
    red[(y * SIDE + x) as usize]
}

/// The brightest of the two pixels either side of the middle.
fn middle(red: &[u8], along: u32, across_x: bool) -> u8 {
    let (a, b) = match across_x {
        true => (at(red, 31, along), at(red, 32, along)),
        false => (at(red, along, 31), at(red, along, 32)),
    };
    a.max(b)
}

#[test]
fn a_line_lands_where_the_camera_puts_it() {
    // Along the X axis through the middle of the view.
    let Some(red) = draw(&[seg([-100.0, 0.0], [100.0, 0.0], 200.0, 0.0)], view(0.0)) else {
        return;
    };
    let lit = middle(&red, 10, false);
    assert!(lit > 170, "lit on the middle row: {lit}");
    assert_eq!(at(&red, 10, 5), 0, "dark well above it");
    assert_eq!(at(&red, 10, 58), 0, "dark well below it");
}

#[test]
fn a_turned_view_turns_the_line() {
    let quarter = std::f32::consts::FRAC_PI_2;
    let Some(red) = draw(
        &[seg([-100.0, 0.0], [100.0, 0.0], 200.0, 0.0)],
        view(quarter),
    ) else {
        return;
    };
    let lit = middle(&red, 10, true);
    assert!(lit > 170, "lit down the middle column: {lit}");
    assert_eq!(
        at(&red, 10, 31).max(at(&red, 10, 32)),
        0,
        "the middle row away from it is dark"
    );
}

#[test]
fn the_tiniest_objects_are_thinned_as_the_tiles_thin_them() {
    // 0.4 units at 0.25 points a unit is 0.1 points: drawn only when its
    // pick is under 0.2 (see `insert_paint::strength`).
    let kept = seg([-100.0, 0.0], [100.0, 0.0], 0.4, 0.1);
    let left = seg([-100.0, 0.0], [100.0, 0.0], 0.4, 0.9);
    let (Some(with), Some(without)) = (draw(&[kept], view(0.0)), draw(&[left], view(0.0))) else {
        return;
    };
    let faint = middle(&with, 10, false);
    assert!(
        faint > 0 && faint < 150,
        "a picked one shows, faint: {faint}"
    );
    assert_eq!(middle(&without, 10, false), 0, "the others are left out");
}

/// A red line from -100 to 100 along the X axis with dashes and gaps 40
/// units long, laid as `dashes::fit` lays them: dashes at -100 to -60, -20 to
/// 20 and 60 to 100 (pixels 7 to 17, 27 to 37 and 47 to 57).
fn dashed_line(zoom_points: f32) -> Option<Vec<u8>> {
    use loricad_core::StrokeElement::{Dash, Gap};
    let elements = [Dash(40.0), Gap(40.0)];
    let fit = super::super::dashes::fit(200.0, false, &elements, 1.0)?;
    let mut patterns = super::super::dashes::Patterns::default();
    let pattern = patterns.index(loricad_core::LinetypeId(50), &elements)?;
    let line = DashSeg {
        seg: seg([-100.0, 0.0], [100.0, 0.0], 200.0, 0.0),
        dist: 0.0,
        lo: fit.lo as f32,
        hi: fit.hi as f32,
        scale: fit.scale as f32,
        stretch: fit.stretch as f32,
        pattern,
    };
    let uniform = ViewUniform {
        zoom_points,
        ..view(0.0)
    };
    render(Input::Dashed(&[line], &patterns.rows), uniform)
}

#[test]
fn a_linetype_cuts_the_line_into_its_dashes() {
    let Some(red) = dashed_line(0.25) else {
        return;
    };
    for x in [12, 32, 52] {
        let lit = middle(&red, x, false);
        assert!(lit > 170, "a dash at {x}: {lit}");
    }
    for x in [22, 42] {
        assert_eq!(middle(&red, x, false), 0, "a gap at {x}");
    }
}

#[test]
fn a_repeat_under_six_points_is_drawn_solid() {
    // 80 units a repeat at 0.05 points a unit is 4 points.
    let Some(red) = dashed_line(0.05) else {
        return;
    };
    for x in [12, 22, 32, 42, 52] {
        let lit = middle(&red, x, false);
        assert!(lit > 170, "solid at {x}: {lit}");
    }
}

/// A square fill from -`half` to `half` about the origin, of `rgba`, at
/// `order` in the drawing order.
fn square(half: f32, rgba: [u8; 4], order: u32) -> Vec<FillVertex> {
    let corner = |x: f32, y: f32| FillVertex {
        hi: [x, y],
        lo: [0.0; 2],
        rgba,
        size: 2.0 * half,
        pick: 0.0,
        order,
        lit: 0,
    };
    let (a, b) = (-half, half);
    [(a, a), (b, a), (b, b), (a, a), (b, b), (a, b)]
        .into_iter()
        .map(|(x, y)| corner(x, y))
        .collect()
}

/// A red line along the X axis and a green square over the middle, each at
/// its place in the drawing order (`orders` of them).
fn line_and_square(line: u32, fill: u32) -> Option<Vec<u8>> {
    let mut red = seg([-100.0, 0.0], [100.0, 0.0], 200.0, 0.0);
    red.order = line;
    let green = square(40.0, [0, 255, 0, 255], fill);
    let uniform = ViewUniform {
        orders: 2,
        ..view(0.0)
    };
    render(Input::Filled(&green, &[red]), uniform)
}

#[test]
fn a_later_fill_hides_a_line_drawn_before_it() {
    let Some(red) = line_and_square(0, 1) else {
        return;
    };
    assert_eq!(middle(&red, 32, false), 0, "hidden under the square");
    assert!(middle(&red, 12, false) > 170, "shown beside it");
}

#[test]
fn a_later_line_shows_over_a_fill_drawn_before_it() {
    let Some(red) = line_and_square(1, 0) else {
        return;
    };
    assert!(middle(&red, 32, false) > 170, "over the square");
}

#[test]
fn the_background_colour_is_the_marker_for_masks() {
    let mask = square(40.0, super::super::fills::BACKGROUND, 1);
    let mut line = seg([-100.0, 0.0], [100.0, 0.0], 200.0, 0.0);
    line.order = 0;
    let uniform = ViewUniform {
        orders: 2,
        background: [0.0, 0.0, 1.0, 1.0],
        ..view(0.0)
    };
    let Some(red) = render(Input::Filled(&mask, &[line]), uniform) else {
        return;
    };
    assert_eq!(middle(&red, 32, false), 0, "the mask hides the line");
    assert!(middle(&red, 12, false) > 170, "beside it the line shows");
}

#[path = "glyph_render_tests.rs"]
mod glyphs;

#[path = "mark_render_tests.rs"]
mod marks;

#[path = "health_render_tests.rs"]
mod health;
