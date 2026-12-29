//! What the paint pipelines share: the frame's globals, clip shapes and
//! gradients (bind group 0), the shader code in `common.wgsl`, and how an
//! instanced pipeline is built.

use super::upload::{Upload, Writer};
use crate::scene::{affine_invert, ClipShape, GpuGradientLayer, PaintList};

/// What a render pass draws into: the size of its target, and where on the
/// surface the target's top left lies (not at 0 for the part of the surface
/// that a group is drawn into). In device pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PassView {
    pub viewport: [f32; 2],
    pub origin: [f32; 2],
}

/// `Clip` in `common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuClip {
    inverse: [f32; 4],
    offset: [f32; 2],
    scale: f32,
    parent: u32,
    rect: [f32; 4],
    radius: [f32; 4],
}

/// A clip shape in device pixels, as the shader reads it.
fn gpu_clip(clip: &ClipShape, scale: f32) -> GpuClip {
    // A clip squeezed to nothing has no inverse, and shows nothing.
    let inverse = affine_invert(clip.xf).unwrap_or([0.0, 0.0, 0.0, 0.0, -1.0e9, -1.0e9]);
    let det = (clip.xf[0] * clip.xf[3] - clip.xf[1] * clip.xf[2]).abs();
    GpuClip {
        inverse: [inverse[0], inverse[1], inverse[2], inverse[3]],
        offset: [inverse[4] * scale, inverse[5] * scale],
        scale: det.sqrt().max(0.001),
        parent: clip.parent,
        rect: clip.rect.map(|v| v * scale),
        radius: clip.radius.map(|v| v * scale),
    }
}

/// A gradient layer in device pixels. Its points scale with the frame; its
/// step and inverse radii, which are per px, shrink.
fn gpu_gradient(layer: &GpuGradientLayer, scale: f32) -> GpuGradientLayer {
    let [a, b, c, d] = layer.geom;
    GpuGradientLayer {
        geom: [a * scale, b * scale, c / scale, d / scale],
        ..*layer
    }
}

/// Bind group 0 of every paint pipeline. The views of the frame's passes
/// are in one buffer, a pass binds its own with `offset`.
pub struct FrameBindings {
    pub layout: wgpu::BindGroupLayout,
    globals: Upload,
    /// Bytes from one pass's view to the next.
    stride: u64,
    clips: Upload,
    gradients: Upload,
    gradient_stops: Upload,
    /// Made by the first `prepare`.
    bind_group: Option<wgpu::BindGroup>,
}

impl FrameBindings {
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, visibility, ty, has_dynamic_offset| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset,
                min_binding_size: None,
            },
            count: None,
        };
        let storage = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame bgl"),
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BufferBindingType::Uniform,
                    true,
                ),
                entry(1, wgpu::ShaderStages::FRAGMENT, storage, false),
                entry(2, wgpu::ShaderStages::FRAGMENT, storage, false),
                entry(3, wgpu::ShaderStages::FRAGMENT, storage, false),
            ],
        });
        let align = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let stride = (std::mem::size_of::<PassView>() as u64).div_ceil(align) * align;
        let storage = wgpu::BufferUsages::STORAGE;
        Self {
            layout,
            globals: Upload::new("frame globals", wgpu::BufferUsages::UNIFORM),
            stride,
            clips: Upload::new("clip shapes", storage),
            gradients: Upload::new("gradient layers", storage),
            gradient_stops: Upload::new("gradient stops", storage),
            bind_group: None,
        }
    }

    /// Sets the group for the frame's pass `index`, the main one being 0.
    pub fn bind(&self, pass: &mut wgpu::RenderPass<'_>, index: usize) {
        let offset = (index as u64 * self.stride) as u32;
        pass.set_bind_group(0, self.bind_group.as_ref(), &[offset]);
    }

    /// Upload the frame's passes, the main one first, and its clips.
    pub fn prepare(
        &mut self,
        to: &mut Writer<'_>,
        passes: &[PassView],
        paint: &PaintList,
        scale: f32,
    ) {
        let mut views = vec![0u8; passes.len() * self.stride as usize];
        for (slot, view) in views.chunks_mut(self.stride as usize).zip(passes) {
            slot[..std::mem::size_of::<PassView>()].copy_from_slice(bytemuck::bytes_of(view));
        }
        // Index 0 of the clips stands for no clip and is never read.
        let mut clips = vec![<GpuClip as bytemuck::Zeroable>::zeroed()];
        clips.extend(paint.clips.iter().map(|clip| gpu_clip(clip, scale)));
        // A storage binding can't be empty, so an empty list still gets a slot.
        let mut gradients: Vec<GpuGradientLayer> = paint
            .gradients
            .iter()
            .map(|layer| gpu_gradient(layer, scale))
            .collect();
        if gradients.is_empty() {
            gradients.push(bytemuck::Zeroable::zeroed());
        }
        let no_stops = [bytemuck::Zeroable::zeroed()];
        let stops = match &paint.gradient_stops[..] {
            [] => &no_stops,
            stops => stops,
        };
        let replaced = [
            self.globals.write(to, &views),
            self.clips.write(to, &clips),
            self.gradients.write(to, &gradients),
            self.gradient_stops.write(to, stops),
        ];
        if replaced.contains(&true) {
            self.bind_group = self.bind_group(to.device);
        }
    }

    fn bind_group(&self, device: &wgpu::Device) -> Option<wgpu::BindGroup> {
        let globals = wgpu::BufferBinding {
            buffer: self.globals.buffer()?,
            offset: 0,
            size: wgpu::BufferSize::new(std::mem::size_of::<PassView>() as u64),
        };
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame bg"),
            layout: &self.layout,
            entries: &[
                entry(0, wgpu::BindingResource::Buffer(globals)),
                entry(1, self.clips.buffer()?.as_entire_binding()),
                entry(2, self.gradients.buffer()?.as_entire_binding()),
                entry(3, self.gradient_stops.buffer()?.as_entire_binding()),
            ],
        }))
    }
}

/// Compile `source` with `common.wgsl` in front of it.
pub fn shader_module(device: &wgpu::Device, label: &str, source: &str) -> wgpu::ShaderModule {
    let source = [include_str!("common.wgsl"), source].concat();
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

/// One triangle-strip instanced pipeline from an existing shader and layout.
pub fn render_pipeline(
    device: &wgpu::Device,
    label: &str,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    (vertex, fragment): (&str, &str),
    instance: wgpu::VertexBufferLayout<'_>,
    (format, blend): (wgpu::TextureFormat, wgpu::BlendState),
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers: &[Some(instance)],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// A pipeline that draws one strip of two triangles per instance, blended
/// over what is there. `source` follows `common.wgsl` in the shader.
pub fn instanced_pipeline(
    device: &wgpu::Device,
    label: &str,
    source: &str,
    layouts: &[Option<&wgpu::BindGroupLayout>],
    instance: wgpu::VertexBufferLayout<'_>,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    blended_pipeline(
        device,
        label,
        source,
        layouts,
        instance,
        (format, wgpu::BlendState::ALPHA_BLENDING),
    )
}

/// `instanced_pipeline` for a target of `format` that blends as asked.
pub fn blended_pipeline(
    device: &wgpu::Device,
    label: &str,
    source: &str,
    layouts: &[Option<&wgpu::BindGroupLayout>],
    instance: wgpu::VertexBufferLayout<'_>,
    target: (wgpu::TextureFormat, wgpu::BlendState),
) -> wgpu::RenderPipeline {
    let shader = shader_module(device, label, source);
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: layouts,
        immediate_size: 0,
    });
    render_pipeline(
        device,
        label,
        &shader,
        &layout,
        ("vs_main", "fs_main"),
        instance,
        target,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::IDENTITY;

    #[test]
    fn a_clip_scales_to_device_pixels() {
        let clip = ClipShape {
            rect: [10.0, 20.0, 30.0, 40.0],
            radius: [4.0; 4],
            xf: IDENTITY,
            parent: 3,
        };
        let gpu = gpu_clip(&clip, 2.0);
        assert_eq!(gpu.rect, [20.0, 40.0, 60.0, 80.0]);
        assert_eq!(gpu.radius, [8.0; 4]);
        assert_eq!(gpu.inverse, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!((gpu.scale, gpu.parent), (1.0, 3));
    }

    #[test]
    fn a_gradient_scales_its_points_and_its_steps_inversely() {
        let layer = GpuGradientLayer {
            radial: 0,
            first: 3,
            count: 2,
            _pad: 0,
            geom: [10.0, 20.0, 0.5, 0.25],
        };
        let gpu = gpu_gradient(&layer, 2.0);
        assert_eq!(gpu.geom, [20.0, 40.0, 0.25, 0.125]);
        assert_eq!((gpu.radial, gpu.first, gpu.count), (0, 3, 2));
    }

    #[test]
    fn a_turned_clip_is_read_in_its_own_frame() {
        // A quarter turn, twice the size, moved 5 to the right.
        let clip = ClipShape {
            rect: [0.0, 0.0, 10.0, 10.0],
            radius: [0.0; 4],
            xf: [0.0, 2.0, -2.0, 0.0, 5.0, 0.0],
            parent: 0,
        };
        let gpu = gpu_clip(&clip, 1.0);
        assert_eq!(gpu.scale, 2.0);
        // (3, 4) lands on (-8 + 5, 6); the inverse leads back.
        let (x, y) = (-3.0, 6.0);
        let [a, b, c, d] = gpu.inverse;
        assert_eq!(
            [a * x + c * y + gpu.offset[0], b * x + d * y + gpu.offset[1]],
            [3.0, 4.0]
        );
    }
}
