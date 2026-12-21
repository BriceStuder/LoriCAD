//! How the GPU drawing's pipelines are made: one shader module, and what
//! differs between them (entry points, vertex buffers, bindings and how each
//! meets the depth of the drawing order).

use egui_wgpu::wgpu;

/// What differs between the pipelines.
pub struct Kind<'a> {
    pub entry: (&'a str, &'a str),
    pub buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    pub layouts: &'a [Option<&'a wgpu::BindGroupLayout>],
    pub role: Role,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    /// A strip of four corners for each instance: tested against the depth,
    /// not written to it.
    Line,
    /// Triangles that write the depth: they hide what comes before them.
    Fill,
    /// Triangles tested against the depth, not written to it (glyphs).
    Glyph,
    /// A strip of four corners for each instance over everything drawn
    /// before it, whatever the depth (the selection's lines).
    Over,
    /// As `Over`, writing the nearest depth so that each pixel is drawn
    /// once, however many of its segments overlap it (the selection's
    /// translucent glow).
    Glow,
    /// The view's rectangle, putting the depth back to the far end (no
    /// colour), so another view drawn before it in the pass cannot hide it.
    Reset,
}

/// How a kind meets the depth of the drawing order in a pass with `format`
/// for depth: fills write it and are hidden by later fills, lines and glyphs
/// are only hidden by later fills. Without a depth buffer everything is
/// drawn in the order given.
fn depth_of(format: Option<wgpu::TextureFormat>, role: Role) -> Option<wgpu::DepthStencilState> {
    use wgpu::CompareFunction::{Always, Less, LessEqual};
    let (write, compare) = match role {
        Role::Line | Role::Glyph => (false, LessEqual),
        Role::Fill => (true, Less),
        Role::Over => (false, Always),
        Role::Glow => (true, Less),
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

pub fn uniform_layout(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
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

/// The view's binding: its uniform, and the selection's marks
/// (`marks.rs`), which the vertex shaders read.
pub fn view_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("loricad lines view"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Uint,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

/// A vertex buffer of `T`, read once per vertex or once per instance.
pub fn buffer<'a, T>(
    instance: bool,
    attributes: &'a [wgpu::VertexAttribute],
) -> Option<wgpu::VertexBufferLayout<'a>> {
    Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<T>() as u64,
        step_mode: match instance {
            true => wgpu::VertexStepMode::Instance,
            false => wgpu::VertexStepMode::Vertex,
        },
        attributes,
    })
}

/// What every pipeline of one device shares.
pub struct Maker<'a> {
    pub device: &'a wgpu::Device,
    pub shader: wgpu::ShaderModule,
    pub format: wgpu::TextureFormat,
    pub samples: u32,
    pub depth: Option<wgpu::TextureFormat>,
}

impl Maker<'_> {
    pub fn make(&self, kind: Kind<'_>) -> wgpu::RenderPipeline {
        let device = self.device;
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("loricad lines"),
            bind_group_layouts: kind.layouts,
            immediate_size: 0,
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("loricad lines"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some(kind.entry.0),
                compilation_options: Default::default(),
                buffers: kind.buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some(kind.entry.1),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: match kind.role {
                        Role::Reset => wgpu::ColorWrites::empty(),
                        _ => wgpu::ColorWrites::ALL,
                    },
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: match kind.role {
                    Role::Fill | Role::Glyph => wgpu::PrimitiveTopology::TriangleList,
                    Role::Line | Role::Over | Role::Glow | Role::Reset => {
                        wgpu::PrimitiveTopology::TriangleStrip
                    }
                },
                ..Default::default()
            },
            depth_stencil: depth_of(self.depth, kind.role),
            multisample: wgpu::MultisampleState {
                count: self.samples.max(1),
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        })
    }
}
