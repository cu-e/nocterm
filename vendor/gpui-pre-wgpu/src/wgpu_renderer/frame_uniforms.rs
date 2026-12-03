// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::{DevicePixels, GammaParams, GlobalParams, Size, path_region::PathRegion};
use std::num::NonZeroU64;

/// Owns the uniform data and bindings for one renderer device and remembers
/// the values last queued for its buffer.
pub(super) struct FrameUniforms {
    buffer: wgpu::Buffer,
    main_binding: wgpu::BindGroup,
    path_binding: wgpu::BindGroup,
    path_offset: u64,
    gamma_offset: u64,
    main_params: Option<(Size<DevicePixels>, bool, Option<PathRegion>)>,
    path_region: Option<PathRegion>,
    gamma_params: Option<GammaParams>,
}

impl FrameUniforms {
    pub(super) fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let globals_size = size_of::<GlobalParams>() as u64;
        let gamma_size = size_of::<GammaParams>() as u64;
        let path_offset = globals_size.next_multiple_of(alignment);
        let gamma_offset = (path_offset + globals_size).next_multiple_of(alignment);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals_buffer"),
            size: gamma_offset + gamma_size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = |label, globals_offset| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &buffer,
                            offset: globals_offset,
                            size: NonZeroU64::new(globals_size),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &buffer,
                            offset: gamma_offset,
                            size: NonZeroU64::new(gamma_size),
                        }),
                    },
                ],
            })
        };

        Self {
            main_binding: bind("globals_bind_group", 0),
            path_binding: bind("path_globals_bind_group", path_offset),
            buffer,
            path_offset,
            gamma_offset,
            main_params: None,
            path_region: None,
            gamma_params: None,
        }
    }

    pub(super) fn main_binding(&self) -> &wgpu::BindGroup {
        &self.main_binding
    }

    pub(super) fn path_binding(&self) -> &wgpu::BindGroup {
        &self.path_binding
    }

    pub(super) fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        size: Size<DevicePixels>,
        premultiplied: bool,
        path_region: Option<PathRegion>,
        gamma: GammaParams,
    ) {
        let pixels = |size: Size<DevicePixels>| [size.width.0 as f32, size.height.0 as f32];
        let path = path_region.or(self.path_region);
        let origin = path.map_or([0.0, 0.0], |region| region.origin.map(|pixel| pixel as f32));
        let extent = path.map_or([1.0, 1.0], |region| pixels(region.extent));
        let main_params = (size, premultiplied, path);
        if self.main_params != Some(main_params) {
            let globals = GlobalParams {
                viewport_size: pixels(size),
                premultiplied_alpha: u32::from(premultiplied),
                pad: 0,
                path_origin: origin,
                path_extent: extent,
            };
            queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&globals));
            self.main_params = Some(main_params);
        }

        if let Some(region) = path_region
            && Some(region) != self.path_region
        {
            let globals = GlobalParams {
                viewport_size: extent,
                premultiplied_alpha: 0,
                pad: 0,
                path_origin: origin,
                path_extent: extent,
            };
            queue.write_buffer(&self.buffer, self.path_offset, bytemuck::bytes_of(&globals));
            self.path_region = Some(region);
        }

        let gamma_bytes = bytemuck::bytes_of(&gamma);
        if self.gamma_params.as_ref().map(bytemuck::bytes_of) != Some(gamma_bytes) {
            queue.write_buffer(&self.buffer, self.gamma_offset, gamma_bytes);
            self.gamma_params = Some(gamma);
        }
    }
}
