//! Instanced rounded-quad pipelines on wgpu: three pipelines from `quad.wgsl`
//! draw every box, border, shadow, caret and scrollbar from `PaintQuad`s.
//! Plain boxes (fill, rounded corners, clip, opacity, solid borders) take the
//! plain one, shadows a small one of their own, and gradients and visible
//! dashed or dotted borders the full one. The last two compile on background
//! threads at startup, and only a frame that needs one waits for it.

use std::thread::JoinHandle;

use super::frame::{render_pipeline, shader_module, FrameBindings};
use super::upload::{Upload, Writer};
use crate::paint::color::Color;
use crate::scene::{BorderStyle, PaintQuad};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    rect: [f32; 4],
    radius: [f32; 4],
    bg: [f32; 4],
    /// Top, right, bottom, left.
    border_widths: [f32; 4],
    /// The same, as 0xAARRGGBB.
    border_colors: [u32; 4],
    clip: [f32; 4],
    /// Shadow blur sigma (0 = a plain quad) and reach.
    shadow: [f32; 2],
    border_style: u32,
    clip_shape: u32,
    /// Affine translation and linear part.
    xf_t: [f32; 2],
    xf: [f32; 4],
    /// First layer and layer count in the gradient buffers; count 0 = none.
    gradient: [u32; 2],
    opacity: f32,
}

const INSTANCE_ATTRS: &[wgpu::VertexAttribute] = &wgpu::vertex_attr_array![
    0 => Float32x4,
    1 => Float32x4,
    2 => Float32x4,
    3 => Float32x4,
    4 => Uint32x4,
    5 => Float32x4,
    6 => Float32x2,
    7 => Uint32x2,
    8 => Float32x2,
    9 => Float32x4,
    10 => Uint32x2,
    11 => Float32,
];

fn instance_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Instance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: INSTANCE_ATTRS,
    }
}

/// One quad in device pixels, as the shader reads it.
fn instance_for(q: &PaintQuad, scale: f32) -> Instance {
    let scaled = |v: [f32; 4]| v.map(|c| c * scale);
    Instance {
        rect: scaled(q.rect),
        radius: scaled(q.radius),
        bg: q.bg.0,
        border_widths: scaled(q.border.widths),
        border_colors: q.border.colors.map(Color::to_argb),
        clip: scaled(q.clip.rect),
        shadow: [q.shadow.sigma * scale, q.shadow.reach * scale],
        border_style: q.border.style as u32,
        clip_shape: q.clip.shape,
        // The affine's translation is in logical px and scales with the
        // frame; its linear part is unitless and passes through.
        xf_t: [q.xf[4] * scale, q.xf[5] * scale],
        xf: [q.xf[0], q.xf[1], q.xf[2], q.xf[3]],
        gradient: [q.gradient.first, q.gradient.count],
        opacity: q.opacity,
    }
}

/// Which pipeline draws a quad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuadKind {
    Plain,
    Shadow,
    /// Gradients and visible dashed or dotted borders.
    Full,
}

fn kind_of(q: &PaintQuad) -> QuadKind {
    if q.shadow.sigma > 0.0 {
        QuadKind::Shadow
    } else if q.gradient.count > 0
        || (q.border.style != BorderStyle::Solid && q.border.is_visible())
    {
        QuadKind::Full
    } else {
        QuadKind::Plain
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    kind: QuadKind,
    start: usize,
    end: usize,
}

/// Group contiguous quads of the same kind without changing their order.
/// `force_full` draws the plain ones with the full pipeline.
fn push_runs(quads: &[PaintQuad], force_full: bool, runs: &mut Vec<Run>) {
    runs.clear();
    for (i, q) in quads.iter().enumerate() {
        let kind = match kind_of(q) {
            QuadKind::Plain if force_full => QuadKind::Full,
            kind => kind,
        };
        match runs.last_mut() {
            Some(run) if run.kind == kind => run.end = i + 1,
            _ => runs.push(Run {
                kind,
                start: i,
                end: i + 1,
            }),
        }
    }
}

/// The runs (clipped to `start..end`) that cover a paint layer's quad range.
fn runs_in(runs: &[Run], start: usize, end: usize) -> impl Iterator<Item = Run> + '_ {
    let first = if start < end {
        runs.partition_point(|run| run.end <= start)
    } else {
        runs.len()
    };
    runs[first..]
        .iter()
        .take_while(move |run| run.start < end)
        .map(move |run| Run {
            kind: run.kind,
            start: run.start.max(start),
            end: run.end.min(end),
        })
}

/// A pipeline compiled on a background thread and joined on first use.
enum DeferredPipeline {
    Building(Option<JoinHandle<wgpu::RenderPipeline>>),
    Ready(wgpu::RenderPipeline),
}

impl DeferredPipeline {
    /// Builds on a thread called `name`, or here if none can be started.
    fn new(name: &str, build: impl Fn() -> wgpu::RenderPipeline + Clone + Send + 'static) -> Self {
        let thread = std::thread::Builder::new().name(name.into());
        match thread.spawn(build.clone()) {
            Ok(handle) => Self::Building(Some(handle)),
            Err(_) => Self::Ready(build()),
        }
    }

    fn wait(&mut self) {
        if let Self::Building(handle) = self {
            let pipeline = handle
                .take()
                .expect("deferred pipeline handle taken once")
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            *self = Self::Ready(pipeline);
        }
    }

    fn ready(&self) -> Option<&wgpu::RenderPipeline> {
        match self {
            Self::Ready(pipeline) => Some(pipeline),
            Self::Building(_) => None,
        }
    }
}

impl Drop for DeferredPipeline {
    fn drop(&mut self) {
        if let Self::Building(handle) = self {
            if let Some(handle) = handle.take() {
                let _ = handle.join();
            }
        }
    }
}

pub struct QuadPipeline {
    plain: wgpu::RenderPipeline,
    shadow: DeferredPipeline,
    full: DeferredPipeline,
    instances: Upload,
    instance_count: u32,
    runs: Vec<Run>,
    #[cfg(test)]
    force_full: bool,
}

impl QuadPipeline {
    pub fn new(device: &wgpu::Device, frame: &FrameBindings, format: wgpu::TextureFormat) -> Self {
        let source = [include_str!("quad.wgsl"), include_str!("gradient.wgsl")].concat();
        let shader = shader_module(device, "quads", &source);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quads"),
            bind_group_layouts: &[Some(&frame.layout)],
            immediate_size: 0,
        });
        let target = (format, wgpu::BlendState::ALPHA_BLENDING);
        let build = |label: &'static str, entry_points: (&'static str, &'static str)| {
            let (device, shader, layout) = (device.clone(), shader.clone(), layout.clone());
            move || {
                render_pipeline(
                    &device,
                    label,
                    &shader,
                    &layout,
                    entry_points,
                    instance_layout(),
                    target,
                )
            }
        };
        // Off the startup path, so an app waits only for what it draws.
        let shadow = DeferredPipeline::new(
            "quad-shadow",
            build("quads shadow", ("vs_shadow", "fs_shadow")),
        );
        let full = DeferredPipeline::new("quad-full", build("quads full", ("vs_main", "fs_main")));
        let plain = build("quads plain", ("vs_plain", "fs_plain"))();
        Self {
            plain,
            shadow,
            full,
            instances: Upload::new("quad instances", wgpu::BufferUsages::VERTEX),
            instance_count: 0,
            runs: Vec::new(),
            #[cfg(test)]
            force_full: false,
        }
    }

    pub fn prepare(&mut self, to: &mut Writer<'_>, quads: &[PaintQuad], scale: f32) {
        #[cfg(test)]
        let force_full = self.force_full;
        #[cfg(not(test))]
        let force_full = false;
        push_runs(quads, force_full, &mut self.runs);
        for run in &self.runs {
            match run.kind {
                QuadKind::Plain => {}
                QuadKind::Shadow => self.shadow.wait(),
                QuadKind::Full => self.full.wait(),
            }
        }
        let instances: Vec<Instance> = quads.iter().map(|q| instance_for(q, scale)).collect();

        self.instance_count = instances.len() as u32;
        self.instances.write(to, &instances);
    }

    /// Draw instances `start..end` (a paint layer's quads). The caller has
    /// set the frame's bind group.
    pub fn render_range(&self, pass: &mut wgpu::RenderPass<'_>, start: usize, end: usize) {
        let Some(buf) = self.instances.buffer() else {
            return;
        };
        let end = end.min(self.instance_count as usize);
        if start >= end {
            return;
        }
        pass.set_vertex_buffer(0, buf.slice(..));
        for run in runs_in(&self.runs, start, end) {
            let pipeline = match run.kind {
                QuadKind::Plain => Some(&self.plain),
                QuadKind::Shadow => self.shadow.ready(),
                QuadKind::Full => self.full.ready(),
            };
            pass.set_pipeline(pipeline.expect("prepare waits for the pipelines the runs need"));
            pass.draw(0..4, run.start as u32..run.end as u32);
        }
    }

    #[cfg(test)]
    pub(crate) fn set_force_full(&mut self, force: bool) {
        self.force_full = force;
    }

    #[cfg(test)]
    pub(crate) fn shadow_and_full_joined(&self) -> (bool, bool) {
        (self.shadow.ready().is_some(), self.full.ready().is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Border, BorderStyle, Clip, Shadow, IDENTITY};

    fn plain() -> PaintQuad {
        PaintQuad::fill(
            [10.0, 20.0, 100.0, 50.0],
            Color([1.0, 0.5, 0.0, 0.5]),
            Clip::NONE,
            IDENTITY,
        )
    }

    fn quad() -> PaintQuad {
        PaintQuad {
            radius: [4.0, 8.0, 0.0, 2.0],
            border: Border {
                widths: [2.0, 0.0, 1.0, 0.0],
                colors: [Color([0.0, 0.0, 1.0, 1.0]); 4],
                style: BorderStyle::Dotted,
            },
            ..plain()
        }
    }

    fn shadow_quad() -> PaintQuad {
        PaintQuad {
            shadow: Shadow {
                sigma: 3.0,
                reach: 9.0,
            },
            ..plain()
        }
    }

    fn gradient_quad() -> PaintQuad {
        let mut q = plain();
        q.gradient.count = 1;
        q
    }

    fn runs_of(quads: &[PaintQuad]) -> Vec<Run> {
        let mut runs = Vec::new();
        push_runs(quads, false, &mut runs);
        runs
    }

    #[test]
    fn geometry_scales_to_device_pixels() {
        let inst = instance_for(&quad(), 2.0);
        assert_eq!(inst.rect, [20.0, 40.0, 200.0, 100.0]);
        assert_eq!(inst.radius, [8.0, 16.0, 0.0, 4.0]);
        assert_eq!(inst.border_widths, [4.0, 0.0, 2.0, 0.0]);
        assert_eq!(inst.shadow, [0.0; 2]);
    }

    #[test]
    fn colors_are_passed_on_as_they_are() {
        let inst = instance_for(&quad(), 1.0);
        assert_eq!(inst.bg, [1.0, 0.5, 0.0, 0.5]);
        assert_eq!(inst.border_colors, [0xFF00_00FF; 4]);
        assert_eq!(inst.border_style, 2);
    }

    #[test]
    fn gradient_reference_is_passed_through() {
        let mut q = quad();
        assert_eq!(instance_for(&q, 1.0).gradient, [0, 0]);
        q.gradient.first = 5;
        q.gradient.count = 2;
        assert_eq!(instance_for(&q, 1.0).gradient, [5, 2]);
    }

    #[test]
    fn opacity_is_passed_on_apart_from_the_colors() {
        let faded = quad().with_opacity(0.25);
        let inst = instance_for(&faded, 2.0);
        assert_eq!(inst.opacity, 0.25);
        assert_eq!(inst.bg, instance_for(&quad(), 2.0).bg);
        assert_eq!(inst.border_colors, [0xFF00_00FF; 4]);
    }

    #[test]
    fn affine_translation_scales_but_linear_part_does_not() {
        let mut q = quad();
        q.xf = [0.0, 1.0, -1.0, 0.0, 7.0, -3.0];
        let inst = instance_for(&q, 2.0);
        assert_eq!(inst.xf_t, [14.0, -6.0]);
        assert_eq!(inst.xf, [0.0, 1.0, -1.0, 0.0]);
    }

    #[test]
    fn clip_and_shadow_follow_the_scale() {
        let mut q = quad();
        q.clip = Clip {
            rect: [0.0, 0.0, 50.0, 25.0],
            shape: 7,
        };
        q.shadow = Shadow {
            sigma: 3.0,
            reach: 9.0,
        };
        let inst = instance_for(&q, 0.5);
        assert_eq!(inst.clip, [0.0, 0.0, 25.0, 12.5]);
        assert_eq!(inst.clip_shape, 7);
        assert_eq!(inst.shadow, [1.5, 4.5]);
    }

    #[test]
    fn shadows_have_a_kind_and_gradients_and_visible_dashes_or_dots_need_full() {
        assert_eq!(kind_of(&plain()), QuadKind::Plain);
        let solid_bordered = PaintQuad {
            radius: [6.0; 4],
            border: Border::uniform(2.0, Color([0.0, 0.0, 0.0, 1.0])),
            ..plain()
        };
        assert_eq!(kind_of(&solid_bordered), QuadKind::Plain);
        // Dashed or dotted border with zero width or zero alpha stays plain.
        let zero_width_dashed = PaintQuad {
            border: Border {
                widths: [0.0; 4],
                colors: [Color([1.0; 4]); 4],
                style: BorderStyle::Dashed,
            },
            ..plain()
        };
        assert_eq!(kind_of(&zero_width_dashed), QuadKind::Plain);
        let clear_dotted = PaintQuad {
            border: Border {
                widths: [2.0; 4],
                colors: [Color::TRANSPARENT; 4],
                style: BorderStyle::Dotted,
            },
            ..plain()
        };
        assert_eq!(kind_of(&clear_dotted), QuadKind::Plain);
        // Visible dashed/dotted and gradient take the full pipeline.
        assert_eq!(kind_of(&quad()), QuadKind::Full);
        let dashed = PaintQuad {
            border: Border {
                widths: [0.0, 2.0, 0.0, 0.0],
                colors: [Color([0.0, 0.0, 0.0, 0.5]); 4],
                style: BorderStyle::Dashed,
            },
            ..plain()
        };
        assert_eq!(kind_of(&dashed), QuadKind::Full);
        assert_eq!(kind_of(&shadow_quad()), QuadKind::Shadow);
        // A shadow draws no gradient or border of its own.
        let shadow_with_more = PaintQuad {
            shadow: shadow_quad().shadow,
            gradient: gradient_quad().gradient,
            ..quad()
        };
        assert_eq!(kind_of(&shadow_with_more), QuadKind::Shadow);
        assert_eq!(kind_of(&gradient_quad()), QuadKind::Full);
    }

    #[test]
    fn runs_group_adjacent_kinds_and_slice_across_layer_boundaries() {
        assert!(runs_of(&[]).is_empty());

        use QuadKind::{Full, Plain, Shadow};
        let run = |kind, start, end| Run { kind, start, end };
        let quads = [
            plain(),
            plain(),
            shadow_quad(),
            shadow_quad(),
            gradient_quad(),
            quad(),
            plain(),
            shadow_quad(),
            plain(),
            plain(),
        ];
        let runs = runs_of(&quads);
        assert_eq!(
            runs,
            [
                run(Plain, 0, 2),
                run(Shadow, 2, 4),
                run(Full, 4, 6),
                run(Plain, 6, 7),
                run(Shadow, 7, 8),
                run(Plain, 8, 10),
            ]
        );

        // Forcing full moves the plain quads only.
        let mut forced = Vec::new();
        push_runs(&quads, true, &mut forced);
        assert_eq!(
            forced,
            [
                run(Full, 0, 2),
                run(Shadow, 2, 4),
                run(Full, 4, 7),
                run(Shadow, 7, 8),
                run(Full, 8, 10),
            ]
        );

        // A layer starting and ending mid-run clips the outer runs only.
        let slice: Vec<Run> = runs_in(&runs, 3, 9).collect();
        assert_eq!(
            slice,
            [
                run(Shadow, 3, 4),
                run(Full, 4, 6),
                run(Plain, 6, 7),
                run(Shadow, 7, 8),
                run(Plain, 8, 9),
            ]
        );
        // Subrange wholly inside one run.
        let inside: Vec<Run> = runs_in(&runs, 2, 3).collect();
        assert_eq!(inside, [run(Shadow, 2, 3)]);
        // Empty and out-of-range slices yield nothing.
        assert_eq!(runs_in(&runs, 3, 3).count(), 0);
        assert_eq!(runs_in(&runs, 5, 2).count(), 0);
        assert_eq!(runs_in(&runs, 10, 14).count(), 0);
    }
}
