//! What one scene of a view is drawn with besides its buffers: the uniform
//! the shaders read each frame, and the selection's marks (`marks.rs`), in
//! one binding.

use egui_wgpu::wgpu;

use super::lines::ViewUniform;
use super::marks::MARK_WIDTH;

/// A uniform buffer and the selection's marks of `rows` rows
/// (`marks::rows`), bound with `layout` (`pipelines::view_layout`).
pub fn make(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, rows: u32) -> ViewBinding {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("loricad lines view"),
        size: std::mem::size_of::<ViewUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let marks = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("loricad selection marks"),
        size: wgpu::Extent3d {
            width: MARK_WIDTH,
            height: rows,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let marks_view = marks.create_view(&wgpu::TextureViewDescriptor::default());
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("loricad lines view"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&marks_view),
            },
        ],
    });
    ViewBinding {
        buffer,
        group,
        marks,
        rows,
    }
}

/// A scene's uniform buffer and selection marks, bound for its pipelines.
pub struct ViewBinding {
    pub(super) buffer: wgpu::Buffer,
    pub(super) group: wgpu::BindGroup,
    marks: wgpu::Texture,
    rows: u32,
}

impl ViewBinding {
    /// The rows of its marks.
    pub fn rows(&self) -> u32 {
        self.rows
    }

    /// Write the selection's marks (`marks::marks`, as many words as the
    /// texture holds).
    pub fn mark(&self, queue: &wgpu::Queue, bits: &[u32]) {
        if bits.len() != (MARK_WIDTH * self.rows) as usize {
            return;
        }
        queue.write_texture(
            self.marks.as_image_copy(),
            bytemuck::cast_slice(bits),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(MARK_WIDTH * 4),
                rows_per_image: Some(self.rows),
            },
            wgpu::Extent3d {
                width: MARK_WIDTH,
                height: self.rows,
                depth_or_array_layers: 1,
            },
        );
    }
}
