//! The segments on the GPU: one pipeline per device, one vertex buffer of
//! instances per scene, and an egui paint callback that draws the visible
//! runs inside egui's own render pass. All safe Rust: wgpu needs no `unsafe`.

use std::ops::Range;
use std::sync::Arc;

use egui_wgpu::wgpu::util::DeviceExt;
use egui_wgpu::{wgpu, CallbackResources, CallbackTrait, ScreenDescriptor};

use super::scene::Seg;

/// What the shader is told each frame (`View` in `lines.wgsl`; 80 bytes).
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
    pub pad: [u32; 3],
}

/// The pipeline, made once for a device, target and sample count.
pub struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    linear_target: bool,
}

impl Pipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, samples: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("loricad lines"),
            source: wgpu::ShaderSource::Wgsl(include_str!("lines.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("loricad lines view"),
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
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("loricad lines"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Unorm8x4,
            4 => Float32, 5 => Float32, 6 => Float32
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("loricad lines"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Seg>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: samples.max(1),
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            layout,
            linear_target: format.is_srgb(),
        }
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
pub fn upload(device: &wgpu::Device, segs: &[Seg]) -> Option<wgpu::Buffer> {
    (!segs.is_empty()).then(|| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("loricad segments"),
            contents: bytemuck::cast_slice(segs),
            usage: wgpu::BufferUsages::VERTEX,
        })
    })
}

/// One frame's drawing of the lines of one view: runs of segments from one
/// buffer or more.
pub struct Draw {
    pub pipeline: Arc<Pipeline>,
    pub binding: Arc<ViewBinding>,
    pub parts: Vec<(Arc<wgpu::Buffer>, Vec<Range<u32>>)>,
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
        pass.set_pipeline(&self.pipeline.pipeline);
        pass.set_bind_group(0, &self.binding.group, &[]);
        for (segments, runs) in &self.parts {
            pass.set_vertex_buffer(0, segments.slice(..));
            for run in runs {
                pass.draw(0..4, run.clone());
            }
        }
    }
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod render_tests;
