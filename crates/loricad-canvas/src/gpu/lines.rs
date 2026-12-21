//! The segments on the GPU: one pipeline per device, one vertex buffer of
//! instances per scene, and an egui paint callback that draws the visible
//! runs inside egui's own render pass. All safe Rust: wgpu needs no `unsafe`.

use std::ops::Range;
use std::sync::Arc;

use egui_wgpu::wgpu::util::DeviceExt;
use egui_wgpu::{wgpu, CallbackResources, CallbackTrait, ScreenDescriptor};

use super::dashes::{DashSeg, MOST_PATTERNS, ROWS_PER_PATTERN};
use super::fills::FillVertex;
use super::scene::Seg;

/// What the shader is told each frame (`View` in `lines.wgsl`; 96 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ViewUniform {
    pub center_hi: [f32; 2],
    pub center_lo: [f32; 2],
    pub viewport: [f32; 2],
    pub zoom: f32,
    pub zoom_points: f32,
    pub turn: [f32; 2],
    pub ppp: f32,
    pub plain: f32,
    pub foreground: [f32; 4],
    pub linear_target: u32,
    /// How many places in the drawing order the scene gave out.
    pub orders: u32,
    pub pad: [u32; 2],
    pub background: [f32; 4],
}

/// The pipelines (solid and dashed), made once for a device, target and
/// sample count.
pub struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    dashed: wgpu::RenderPipeline,
    fills: wgpu::RenderPipeline,
    /// Only with a depth buffer.
    reset: Option<wgpu::RenderPipeline>,
    layout: wgpu::BindGroupLayout,
    patterns_layout: wgpu::BindGroupLayout,
    linear_target: bool,
}

/// What differs between the pipelines.
struct Kind<'a> {
    entry: (&'a str, &'a str),
    stride: usize,
    attributes: &'a [wgpu::VertexAttribute],
    layouts: &'a [Option<&'a wgpu::BindGroupLayout>],
    role: Role,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    /// A strip of four corners for each instance.
    Line,
    /// Triangles of vertices.
    Fill,
    /// The view's rectangle, putting the depth back to the far end (no
    /// colour), so another view drawn before it in the pass cannot hide it.
    Reset,
}

/// How a kind meets the depth of the drawing order in a pass with `format`
/// for depth: fills write it and are hidden by later fills, lines are only
/// hidden by later fills. Without a depth buffer everything is drawn in the
/// order given (fills, then lines).
fn depth_of(format: Option<wgpu::TextureFormat>, role: Role) -> Option<wgpu::DepthStencilState> {
    use wgpu::CompareFunction::{Always, Less, LessEqual};
    let (write, compare) = match role {
        Role::Line => (false, LessEqual),
        Role::Fill => (true, Less),
        Role::Reset => (true, Always),
    };
    format.map(|format| wgpu::DepthStencilState {
        format,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    })
}

fn uniform_layout(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

impl Pipeline {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        depth: Option<wgpu::TextureFormat>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("loricad lines"),
            source: wgpu::ShaderSource::Wgsl(include_str!("lines.wgsl").into()),
        });
        let layout = uniform_layout(device, "loricad lines view");
        let patterns_layout = uniform_layout(device, "loricad lines patterns");
        let make = |kind: Kind<'_>| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("loricad lines"),
                bind_group_layouts: kind.layouts,
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("loricad lines"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(kind.entry.0),
                    compilation_options: Default::default(),
                    buffers: &[
                        (kind.role != Role::Reset).then_some(wgpu::VertexBufferLayout {
                            array_stride: kind.stride as u64,
                            step_mode: match kind.role {
                                Role::Line => wgpu::VertexStepMode::Instance,
                                _ => wgpu::VertexStepMode::Vertex,
                            },
                            attributes: kind.attributes,
                        }),
                    ],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(kind.entry.1),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: match kind.role {
                            Role::Reset => wgpu::ColorWrites::empty(),
                            _ => wgpu::ColorWrites::ALL,
                        },
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: match kind.role {
                        Role::Fill => wgpu::PrimitiveTopology::TriangleList,
                        _ => wgpu::PrimitiveTopology::TriangleStrip,
                    },
                    ..Default::default()
                },
                depth_stencil: depth_of(depth, kind.role),
                multisample: wgpu::MultisampleState {
                    count: samples.max(1),
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = make(Kind {
            entry: ("vs", "fs"),
            stride: std::mem::size_of::<Seg>(),
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Unorm8x4,
                4 => Float32, 5 => Float32, 6 => Float32, 7 => Uint32
            ],
            layouts: &[Some(&layout)],
            role: Role::Line,
        });
        let dashed = make(Kind {
            entry: ("vs_dashed", "fs_dashed"),
            stride: std::mem::size_of::<DashSeg>(),
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Unorm8x4,
                4 => Float32, 5 => Float32, 6 => Float32, 7 => Uint32,
                8 => Float32, 9 => Float32x2, 10 => Float32x2, 11 => Uint32
            ],
            layouts: &[Some(&layout), Some(&patterns_layout)],
            role: Role::Line,
        });
        let fills = make(Kind {
            entry: ("vs_fill", "fs_fill"),
            stride: std::mem::size_of::<FillVertex>(),
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4,
                3 => Float32, 4 => Float32, 5 => Uint32
            ],
            layouts: &[Some(&layout)],
            role: Role::Fill,
        });
        let reset = depth.map(|_| {
            make(Kind {
                entry: ("vs_reset", "fs_reset"),
                stride: 0,
                attributes: &[],
                layouts: &[],
                role: Role::Reset,
            })
        });
        Self {
            pipeline,
            dashed,
            fills,
            reset,
            layout,
            patterns_layout,
            linear_target: format.is_srgb(),
        }
    }

    /// A scene's table of patterns (`rows`, at most `MOST_PATTERNS`), bound.
    pub fn patterns(&self, device: &wgpu::Device, rows: &[[f32; 4]]) -> wgpu::BindGroup {
        let mut table = vec![[0.0f32; 4]; MOST_PATTERNS * ROWS_PER_PATTERN];
        for (to, row) in table.iter_mut().zip(rows) {
            *to = *row;
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("loricad lines patterns"),
            contents: bytemuck::cast_slice(&table),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("loricad lines patterns"),
            layout: &self.patterns_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        })
    }

    /// A uniform buffer and its binding, one for each view that draws.
    pub fn view_binding(&self, device: &wgpu::Device) -> ViewBinding {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("loricad lines view"),
            size: std::mem::size_of::<ViewUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("loricad lines view"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        ViewBinding { buffer, group }
    }

    pub fn linear_target(&self) -> bool {
        self.linear_target
    }
}

pub struct ViewBinding {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

/// `segs` in a vertex buffer, or none when there are none.
pub fn upload<S: bytemuck::Pod>(device: &wgpu::Device, segs: &[S]) -> Option<wgpu::Buffer> {
    (!segs.is_empty()).then(|| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("loricad segments"),
            contents: bytemuck::cast_slice(segs),
            usage: wgpu::BufferUsages::VERTEX,
        })
    })
}

/// Runs of segments, each from a buffer.
pub type Runs = Vec<(Arc<wgpu::Buffer>, Vec<Range<u32>>)>;

/// One frame's drawing of the lines of one view: runs of fills (vertices),
/// then of solid segments, then of dashed ones with the scene's patterns.
pub struct Draw {
    pub pipeline: Arc<Pipeline>,
    pub binding: Arc<ViewBinding>,
    pub fills: Runs,
    pub parts: Runs,
    pub dashed: Option<(Runs, Arc<wgpu::BindGroup>)>,
    pub view: ViewUniform,
}

impl CallbackTrait for Draw {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        _resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        queue.write_buffer(&self.binding.buffer, 0, bytemuck::bytes_of(&self.view));
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        _resources: &CallbackResources,
    ) {
        self.record(pass);
    }
}

impl Draw {
    /// Draw into `pass`: the depth put back over the view, its fills, then
    /// its lines.
    pub(crate) fn record(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(reset) = &self.pipeline.reset {
            pass.set_pipeline(reset);
            pass.draw(0..4, 0..1);
        }
        if !self.fills.is_empty() {
            pass.set_pipeline(&self.pipeline.fills);
            pass.set_bind_group(0, &self.binding.group, &[]);
            for (vertices, runs) in &self.fills {
                pass.set_vertex_buffer(0, vertices.slice(..));
                for run in runs {
                    pass.draw(run.clone(), 0..1);
                }
            }
        }
        pass.set_pipeline(&self.pipeline.pipeline);
        pass.set_bind_group(0, &self.binding.group, &[]);
        draw_runs(pass, &self.parts);
        if let Some((parts, patterns)) = &self.dashed {
            pass.set_pipeline(&self.pipeline.dashed);
            pass.set_bind_group(0, &self.binding.group, &[]);
            pass.set_bind_group(1, &**patterns, &[]);
            draw_runs(pass, parts);
        }
    }
}

fn draw_runs(pass: &mut wgpu::RenderPass<'_>, parts: &Runs) {
    for (segments, runs) in parts {
        pass.set_vertex_buffer(0, segments.slice(..));
        for run in runs {
            pass.draw(0..4, run.clone());
        }
    }
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod render_tests;
