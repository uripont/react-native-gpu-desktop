//! The sample's scene provider: a depth-tested cube drawn with wgpu into a
//! texture per `<GPUViewport scene="cube">`, which the host then composes
//! like any image. `cube.wgsl` is its shader (the browser harness in
//! examples/webgpu-cube loads the same file).
//!
//! Per-viewport props arrive in the component's `command` prop as JSON,
//! `{"animated": bool, "yaw": number}` (ViewportDemo.tsx); both are optional.

use rngpu_shell::scene_provider::{wgpu, GpuContext, SceneProvider, SceneTextures, SceneView};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

/// The `scene` name the sample app gives its viewports.
pub(crate) const SCENE: &str = "cube";

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Tilt of the cube towards the camera, in radians.
const TILT: f32 = 0.45;

/// What JS asked for through the viewport's `command` prop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Props {
    pub(crate) animated: bool,
    pub(crate) yaw: f32,
}
impl Default for Props {
    fn default() -> Self {
        Self {
            animated: true,
            yaw: 0.,
        }
    }
}
impl Props {
    /// Parses the `command` string; anything missing or malformed keeps its
    /// default, so a viewport without a command spins.
    pub(crate) fn parse(command: &str) -> Self {
        let value: Value = serde_json::from_str(command).unwrap_or(Value::Null);
        let defaults = Self::default();
        Self {
            animated: value["animated"].as_bool().unwrap_or(defaults.animated),
            yaw: value["yaw"].as_f64().map_or(defaults.yaw, |yaw| yaw as f32),
        }
    }
}

/// The cube's angle after a frame of `elapsed` wall time. It only turns
/// while the viewport stays animated across the frame, and by at most
/// 0.1s per frame so a stall does not jump it. A pause freezes the angle,
/// and a resume does not count the paused time.
fn advance_angle(angle: f32, elapsed: Duration, was_animated: bool, animated: bool) -> f32 {
    if animated && was_animated {
        angle + elapsed.as_secs_f32().min(0.1) * 0.65
    } else {
        angle
    }
}

struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}
impl Pipeline {
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cube"),
            source: wgpu::ShaderSource::Wgsl(include_str!("cube.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cube uniforms"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cube layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cube depth"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline, layout }
    }
}

/// One viewport's color and depth targets, uniforms and animation state.
struct Target {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    depth: wgpu::TextureView,
    size: (u32, u32),
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    angle: f32,
    last: Instant,
    props: Props,
}
impl Target {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: (u32, u32)) -> Self {
        let descriptor = wgpu::TextureDescriptor {
            label: Some("cube color"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let texture = device.create_texture(&descriptor);
        let view = texture.create_view(&Default::default());
        let depth = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("cube depth"),
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                ..descriptor
            })
            .create_view(&Default::default());
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cube params"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cube params"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            texture,
            view,
            depth,
            size,
            uniform,
            bind,
            angle: 0.,
            last: Instant::now(),
            // Not animated until the first frame, so it does not jump.
            props: Props {
                animated: false,
                yaw: 0.,
            },
        }
    }
}

/// Draws the cube for every `scene="cube"` viewport the host passes in.
#[derive(Default)]
pub(crate) struct CubeScenes {
    gpu: Option<GpuContext>,
    pipeline: Option<Pipeline>,
    targets: HashMap<i32, Target>,
}

impl SceneProvider for CubeScenes {
    fn install(&mut self, gpu: GpuContext) {
        self.gpu = Some(gpu);
    }

    fn render(
        &mut self,
        device: &wgpu::Device,
        textures: &mut SceneTextures,
        views: &[SceneView],
        scale: f32,
    ) -> bool {
        let Some(gpu) = &self.gpu else {
            return false;
        };
        let cubes: Vec<&SceneView> = views
            .iter()
            .filter(|v| v.scene == SCENE && v.rect[2] > 0. && v.rect[3] > 0.)
            .collect();
        // Release the textures of viewports that unmounted or collapsed.
        let live: HashSet<i32> = cubes.iter().map(|v| v.tag).collect();
        self.targets.retain(|tag, _| {
            let keep = live.contains(tag);
            if !keep {
                textures.remove(*tag);
            }
            keep
        });
        if cubes.is_empty() {
            return false;
        }

        let pipeline = self.pipeline.get_or_insert_with(|| Pipeline::new(device));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("cube frame"),
        });
        let limit = device.limits().max_texture_dimension_2d as f32;
        for view in cubes {
            let size = (
                (view.rect[2] * scale).ceil().clamp(1., limit) as u32,
                (view.rect[3] * scale).ceil().clamp(1., limit) as u32,
            );
            if self.targets.get(&view.tag).is_none_or(|t| t.size != size) {
                let mut target = Target::new(device, &pipeline.layout, size);
                // A resize keeps the phase; a new viewport starts at zero.
                if let Some(old) = self.targets.get(&view.tag) {
                    target.angle = old.angle;
                    target.props = old.props;
                    target.last = old.last;
                }
                textures.put(device, view.tag, &target.texture);
                self.targets.insert(view.tag, target);
            }
            // The entry was inserted above when absent or resized.
            let Some(target) = self.targets.get_mut(&view.tag) else {
                continue;
            };
            let props = Props::parse(view.command);
            let now = Instant::now();
            target.angle = advance_angle(
                target.angle,
                now - target.last,
                target.props.animated,
                props.animated,
            );
            target.last = now;
            target.props = props;
            let values = [
                target.angle + if props.yaw.is_finite() { props.yaw } else { 0. },
                size.0 as f32 / size.1 as f32,
                TILT,
                0.,
            ];
            let bytes: Vec<u8> = values.iter().flat_map(|f| f.to_ne_bytes()).collect();
            gpu.queue.write_buffer(&target.uniform, 0, &bytes);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cube"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.012,
                            g: 0.018,
                            b: 0.03,
                            a: 1.,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline.pipeline);
            pass.set_bind_group(0, &target.bind, &[]);
            pass.draw(0..36, 0..1);
        }
        gpu.queue.submit([encoder.finish()]);
        true
    }

    // The cube sends nothing back to JS.
    fn take_events(&mut self) -> Vec<Value> {
        Vec::new()
    }

    /// One entry per mounted cube, for the headless acceptance run.
    fn diagnostics(&self) -> Vec<Value> {
        let mut tags: Vec<_> = self.targets.keys().copied().collect();
        tags.sort_unstable();
        tags.into_iter()
            .map(|tag| {
                let target = &self.targets[&tag];
                json!({
                    "tag": tag,
                    "ready": true,
                    "size": [target.size.0, target.size.1],
                    "angle": target.angle,
                    "animated": target.props.animated,
                    "yaw": target.props.yaw,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animated_frames_advance_the_angle() {
        let angle = advance_angle(0.0, Duration::from_millis(100), true, true);
        assert!((angle - 0.065).abs() < 1e-6);
    }

    #[test]
    fn a_long_stall_advances_by_at_most_a_tenth_of_a_second() {
        let angle = advance_angle(0.0, Duration::from_secs(5), true, true);
        assert!((angle - 0.065).abs() < 1e-6);
    }

    #[test]
    fn a_paused_viewport_holds_its_angle() {
        assert_eq!(
            advance_angle(1.5, Duration::from_millis(100), true, false),
            1.5
        );
        assert_eq!(
            advance_angle(1.5, Duration::from_millis(100), false, true),
            1.5
        );
    }

    #[test]
    fn props_come_from_the_command_json() {
        assert_eq!(
            Props::parse(r#"{"animated":false,"yaw":0.5}"#),
            Props {
                animated: false,
                yaw: 0.5
            }
        );
    }

    #[test]
    fn a_missing_or_malformed_command_keeps_the_defaults() {
        assert_eq!(Props::parse(""), Props::default());
        assert_eq!(Props::parse("not json"), Props::default());
        assert!(Props::parse(r#"{"yaw":1}"#).animated);
    }
}
