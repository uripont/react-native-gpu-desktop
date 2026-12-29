//! Frame painting shared by the window and headless screenshot paths (the
//! latter doubles as the cross-OS parity test tool): layer ordering of quads,
//! images, text and GPU viewports, and the opacity groups drawn apart (see
//! `groups`).

use crate::paint::color::Color;
use crate::paint::frame::{FrameBindings, PassView};
use crate::paint::glyphs::{GlyphPipeline, Resources};
use crate::paint::groups::Groups;
use crate::paint::images::ImagePipeline;
use crate::paint::quads::QuadPipeline;
use crate::paint::upload::{self, Writer};
use crate::scene;
use crate::text::fonts::make_font_system;

/// The ground of a window whose tree has no background of its own.
const DEFAULT_CLEAR: Color = Color([1.0, 1.0, 1.0, 1.0]);

/// The clear color as the render pass wants it: opaque.
fn clear_color_for(c: Color) -> wgpu::Color {
    let [r, g, b, _] = c.0;
    wgpu::Color {
        r: f64::from(r),
        g: f64::from(g),
        b: f64::from(b),
        a: 1.0,
    }
}

/// How many boxes at the start of the frame each hide everything under them,
/// `area` (logical pixels) being the whole target. The frame can start out as
/// the last one's color instead of drawing them.
fn hidden_ground(paint: &scene::PaintList, area: [f32; 4]) -> usize {
    // What fades as a group is never in the first layer.
    let first_layer = paint.layers.first().map_or(paint.quads.len(), |l| l[0]);
    paint.quads[..first_layer]
        .iter()
        .take_while(|quad| quad.fills(area))
        .count()
}

/// One frame for `Painter::paint`: the paint list, its shaped text and the
/// target.
pub struct FrameJob<'a> {
    pub dst: &'a wgpu::TextureView,
    pub paint: &'a scene::PaintList,
    pub texts: &'a mut [crate::text::TextBlock],
    pub width_px: u32,
    pub height_px: u32,
    pub scale: f32,
    /// The shaped text is unchanged since the last frame, so the prepared
    /// glyphs can be reused.
    pub texts_unchanged: bool,
    /// When `RNGPU_PROFILE` is set: when frame preparation started and
    /// ended.
    pub timing: Option<(std::time::Instant, std::time::Instant)>,
}

pub struct Painter {
    pub font_system: std::rc::Rc<std::cell::RefCell<cosmic_text::FontSystem>>,
    staging: wgpu::util::StagingBelt,
    bindings: FrameBindings,
    quad_pipeline: QuadPipeline,
    pub(crate) image_pipeline: ImagePipeline,
    glyph_pipeline: GlyphPipeline,
    groups: Groups,
    clear_color: wgpu::Color,
    gpu_viewports: crate::viewport::compositor::GpuViewports,
}

/// What a thread of the scope made, or its panic carried on here.
fn joined<T>(thread: std::thread::ScopedJoinHandle<'_, T>) -> T {
    thread
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

impl Painter {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self::prepare(device, format)()
    }

    /// Build pipelines and load fonts before sharing the fonts with Fabric.
    /// The Rc and the application's scene provider stay on the window thread.
    pub(crate) fn prepare(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> impl FnOnce() -> Self + Send + 'static {
        // App-shipped fonts when present (deterministic across OSes and
        // no system scan), system fonts otherwise. Shared (Rc) so the
        // Fabric text-measurement callback shapes with the same faces.
        let font_system = make_font_system().unwrap_or_else(|e| crate::app::fatal(e));
        Self::prepare_with_fonts(device, format, font_system)
    }

    fn prepare_with_fonts(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        font_system: cosmic_text::FontSystem,
    ) -> impl FnOnce() -> Self + Send + 'static {
        let bindings = FrameBindings::new(device);
        // Each compiles its own shaders, the slowest part of a launch on
        // Direct3D 12, so they compile side by side.
        let (quad_pipeline, mut image_pipeline, glyph_pipeline, groups) =
            std::thread::scope(|scope| {
                let quads = scope.spawn(|| QuadPipeline::new(device, &bindings, format));
                let images = scope.spawn(|| ImagePipeline::new(device, &bindings, format));
                let glyphs = scope.spawn(|| GlyphPipeline::new(device, &bindings, format));
                let groups = Groups::new(device, &bindings, format);
                (joined(quads), joined(images), joined(glyphs), groups)
            });
        // SVG text uses the app's fonts: a copy of the database as it is now.
        image_pipeline.set_fonts(std::sync::Arc::new(font_system.db().clone()));

        let staging = upload::staging(device);
        move || Self {
            font_system: std::rc::Rc::new(std::cell::RefCell::new(font_system)),
            staging,
            bindings,
            quad_pipeline,
            image_pipeline,
            glyph_pipeline,
            groups,
            // Until the mounted root view's background is known (see set_clear).
            clear_color: clear_color_for(DEFAULT_CLEAR),
            gpu_viewports: Default::default(),
        }
    }

    pub fn install_scene_device(
        &mut self,
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter: wgpu::Adapter,
        instance: wgpu::Instance,
    ) {
        self.gpu_viewports
            .install_scene_device(device, queue, adapter, instance);
    }
    pub fn take_scene_events(&mut self) -> Vec<serde_json::Value> {
        self.gpu_viewports.take_scene_events()
    }
    pub fn diagnostic_command(&mut self, value: &serde_json::Value) {
        self.gpu_viewports.diagnostic_command(value);
    }
    pub fn diagnostic_scenes(&self) -> Vec<serde_json::Value> {
        self.gpu_viewports.diagnostic_scenes()
    }
    pub fn render_gpu_viewports(
        &mut self,
        device: &wgpu::Device,
        views: &[scene::PaintGpuViewport],
        scale: f32,
    ) -> bool {
        self.gpu_viewports
            .render(device, &mut self.image_pipeline, views, scale)
    }

    /// Set the clear color (the ground behind the tree's own quads; it
    /// shows through antialiased edges at the viewport border). Callers
    /// pass the mounted root view's background, which only exists after
    /// mount, hence not at construction, and is `None` for a tree without
    /// one.
    pub fn set_clear(&mut self, c: Option<Color>) {
        self.clear_color = clear_color_for(c.unwrap_or(DEFAULT_CLEAR));
    }

    /// One paint layer: quads, then images (above backgrounds, below text:
    /// the common z-order for content images), then text.
    fn draw_layer(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        layer: usize,
        ranges: &[[(usize, usize); 3]],
    ) {
        let (qs, qe) = ranges[layer][0];
        self.quad_pipeline.render_range(pass, qs, qe);
        self.image_pipeline.render_layer(pass, layer as u32);
        self.glyph_pipeline.render_layer(pass, layer);
    }

    /// Draws a whole frame into `dst`. Repainting only what changed was tried
    /// and removed: the swapchain does not keep a frame's contents, so it takes
    /// a texture of the window's size and a full-screen copy of it, which cost
    /// as much as drawing the frame.
    pub fn paint(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: FrameJob<'_>) {
        let FrameJob {
            dst,
            paint,
            texts,
            width_px,
            height_px,
            scale,
            texts_unchanged,
            timing,
        } = frame;
        let viewport = [width_px as f32, height_px as f32];
        let plan = self
            .groups
            .plan(device, paint, scale, [width_px, height_px]);
        let mut passes = vec![PassView {
            viewport,
            origin: [0.0; 2],
        }];
        passes.extend(self.groups.views(&plan));
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let mut to = Writer {
            device,
            staging: &mut self.staging,
            encoder: &mut encoder,
        };
        self.bindings.prepare(&mut to, &passes, paint, scale);
        self.quad_pipeline.prepare(&mut to, &paint.quads, scale);
        let image_layer_starts: Vec<usize> = paint.layers.iter().map(|l| l[1]).collect();
        self.image_pipeline
            .prepare(&mut to, queue, &paint.images, &image_layer_starts, scale);
        let mut ranges = paint.layer_ranges();
        let ground = hidden_ground(paint, [0.0, 0.0, viewport[0] / scale, viewport[1] / scale]);
        ranges[0][0].0 = ground;
        let clear_color = match ground {
            0 => self.clear_color,
            n => clear_color_for(paint.quads[n - 1].bg),
        };

        let t2;
        let t3;
        if texts_unchanged {
            t2 = std::time::Instant::now();
            t3 = t2;
        } else {
            let mut fonts = self.font_system.borrow_mut();
            for t in &paint.texts {
                let block = &mut texts[t.text_idx];
                // Width only: it matches the measurement constraint so an
                // unchanged buffer stays clean (no re-shape); vertical
                // overflow is cut when the glyphs are placed.
                block.buffer.set_size(Some(t.size[0]), None);
                block.buffer.shape_until_scroll(&mut fonts, false);
            }
            t2 = std::time::Instant::now();
            let mut with = Resources {
                device,
                queue,
                fonts: &mut fonts,
            };
            self.glyph_pipeline
                .prepare(&mut with, &mut to, paint, texts, viewport, scale);
            t3 = std::time::Instant::now();
        }
        // Asked for with RNGPU_PROFILE, so printed whatever RUST_LOG says.
        if let Some((t0, t1)) = timing {
            eprintln!(
                "paint: prepare={:?} flatten+quads+shape={:?} glyphs={:?}",
                t1 - t0,
                t2 - t1,
                t3 - t2
            );
        }

        self.groups.encode(
            &mut encoder,
            &plan,
            &self.bindings,
            (dst, [width_px, height_px], clear_color),
            |pass, layer| self.draw_layer(pass, layer, &ranges),
        );
        self.staging.finish();
        queue.submit(Some(encoder.finish()));
        self.staging.recall();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fabric::{
        MutDirection, MutGradient, MutLength, MutRadialPosition, MutRadialSize, MutStop,
    };
    use crate::scene::{
        affine_about, Border, BorderStyle, Clip, PaintList, PaintQuad, Shadow, IDENTITY,
    };

    #[test]
    fn clear_color_is_opaque() {
        let grey = clear_color_for(Color([0.5, 0.5, 0.5, 0.3]));
        assert_eq!((grey.r, grey.a), (0.5, 1.0));
    }

    #[test]
    fn only_plain_opaque_boxes_over_the_whole_target_become_its_ground() {
        let area = [0.0, 0.0, 100.0, 50.0];
        let red = Color([1.0, 0.0, 0.0, 1.0]);
        let full = PaintQuad::fill(area, red, Clip::NONE, IDENTITY);
        let ground = |quads: &[PaintQuad]| {
            let mut list = PaintList::default();
            list.quads.extend_from_slice(quads);
            hidden_ground(&list, area)
        };
        let small = PaintQuad {
            rect: [0.0, 0.0, 99.0, 50.0],
            ..full
        };
        assert_eq!(ground(&[]), 0);
        assert_eq!(ground(&[full, full, small, full]), 2);
        let turned = affine_about([0.0, 1.0, -1.0, 0.0, 0.0, 0.0], [50.0, 25.0]);
        let clipped = Clip {
            rect: [0.0, 0.0, 100.0, 40.0],
            shape: 0,
        };
        let others = [
            small,
            full.with_opacity(0.5),
            PaintQuad {
                bg: Color([1.0, 0.0, 0.0, 0.5]),
                ..full
            },
            PaintQuad {
                radius: [0.0, 4.0, 0.0, 0.0],
                ..full
            },
            PaintQuad {
                border: Border::uniform(1.0, red),
                ..full
            },
            PaintQuad {
                shadow: Shadow {
                    sigma: 1.0,
                    reach: 3.0,
                },
                ..full
            },
            PaintQuad { xf: turned, ..full },
            PaintQuad {
                clip: clipped,
                ..full
            },
            PaintQuad {
                clip: Clip {
                    shape: 1,
                    ..Clip::NONE
                },
                ..full
            },
        ];
        for (i, other) in others.into_iter().enumerate() {
            assert_eq!(ground(&[other]), 0, "box {i}");
        }

        // Only the first layer, and not one that fades as a group.
        let mut list = PaintList::default();
        list.push_layer();
        list.quads.push(full);
        assert_eq!(hidden_ground(&list, area), 0);
        let mut list = PaintList::default();
        let mark = list.begin_group();
        list.quads.extend([full.with_opacity(0.5); 2]);
        list.close_group(mark, 0.5);
        assert!(list.quads[0].fills(area), "faded by its group only");
        assert_eq!(hidden_ground(&list, area), 0);
    }

    fn interleaved_scene() -> PaintList {
        let mut list = PaintList::default();
        let stop = |c: Color, pct: f32| MutStop {
            color: Some(c),
            position: Some(MutLength::Percent(pct)),
        };

        // 1. Plain unrounded opaque background fill (integer coords).
        list.quads.push(PaintQuad::fill(
            [4.0, 4.0, 312.0, 232.0],
            Color([0.94, 0.95, 0.97, 1.0]),
            Clip::NONE,
            IDENTITY,
        ));
        // 2. Plain unrounded fill at fractional coords (exercises corner AA).
        list.quads.push(PaintQuad::fill(
            [12.3, 14.7, 90.4, 60.2],
            Color([0.20, 0.45, 0.85, 1.0]),
            Clip::NONE,
            IDENTITY,
        ));
        // 3. Drop shadow overlapping #2.
        list.quads.push(PaintQuad {
            radius: [10.0; 4],
            shadow: Shadow {
                sigma: 4.0,
                reach: 12.0,
            },
            ..PaintQuad::fill(
                [50.0, 28.0, 104.0, 84.0],
                Color([0.05, 0.08, 0.15, 0.55]),
                Clip::NONE,
                IDENTITY,
            )
        });
        // 4. Plain rounded box over the shadow.
        list.quads.push(PaintQuad {
            radius: [10.0, 4.0, 14.0, 2.0],
            ..PaintQuad::fill(
                [60.0, 38.0, 80.0, 60.0],
                Color([0.98, 0.96, 0.90, 1.0]),
                Clip::NONE,
                IDENTITY,
            )
        });
        // 5. Linear gradient + rounded corners + solid border (full).
        let lin = list.add_gradients(
            &[MutGradient::Linear {
                direction: MutDirection::Angle(135.0),
                stops: vec![
                    stop(Color([0.95, 0.30, 0.25, 1.0]), 0.0),
                    stop(Color([0.25, 0.30, 0.95, 0.7]), 100.0),
                ],
            }],
            [90.0, 60.0],
        );
        list.quads.push(PaintQuad {
            radius: [8.0; 4],
            border: Border::uniform(2.0, Color([0.1, 0.1, 0.1, 0.8])),
            gradient: lin,
            ..PaintQuad::fill(
                [115.0, 20.0, 90.0, 60.0],
                Color([0.9, 0.9, 0.2, 1.0]),
                Clip::NONE,
                IDENTITY,
            )
        });
        // 6. Plain box with uniform solid border and rounded corners.
        list.quads.push(PaintQuad {
            radius: [12.0; 4],
            border: Border::uniform(3.0, Color([0.12, 0.55, 0.32, 1.0])),
            ..PaintQuad::fill(
                [175.0, 45.0, 72.0, 56.0],
                Color([0.85, 0.97, 0.88, 1.0]),
                Clip::NONE,
                IDENTITY,
            )
        });
        // 7a. One-sided border (top only).
        list.quads.push(PaintQuad {
            border: Border {
                widths: [4.0, 0.0, 0.0, 0.0],
                colors: [Color([0.85, 0.15, 0.20, 1.0]); 4],
                style: BorderStyle::Solid,
            },
            ..PaintQuad::fill(
                [14.0, 96.0, 64.0, 40.0],
                Color([1.0, 1.0, 1.0, 1.0]),
                Clip::NONE,
                IDENTITY,
            )
        });
        // 7b. Two-sided mismatched widths & colors, one translucent, on rounded box.
        list.quads.push(PaintQuad {
            radius: [6.0, 10.0, 8.0, 4.0],
            border: Border {
                widths: [0.0, 3.0, 6.0, 0.0],
                colors: [
                    Color::TRANSPARENT,
                    Color([0.9, 0.5, 0.1, 0.7]),
                    Color([0.1, 0.2, 0.7, 1.0]),
                    Color::TRANSPARENT,
                ],
                style: BorderStyle::Solid,
            },
            ..PaintQuad::fill(
                [66.0, 102.0, 64.0, 42.0],
                Color([0.95, 0.92, 1.0, 0.9]),
                Clip::NONE,
                IDENTITY,
            )
        });
        // 7c. Four-sided distinct widths & colors (tests miter blending).
        list.quads.push(PaintQuad {
            radius: [4.0, 8.0, 12.0, 0.0],
            border: Border {
                widths: [2.0, 4.0, 6.0, 3.0],
                colors: [
                    Color([0.9, 0.1, 0.1, 1.0]),
                    Color([0.1, 0.8, 0.1, 0.6]),
                    Color([0.1, 0.1, 0.9, 1.0]),
                    Color([0.8, 0.7, 0.0, 0.8]),
                ],
                style: BorderStyle::Solid,
            },
            ..PaintQuad::fill(
                [122.0, 98.0, 68.0, 48.0],
                Color([0.2, 0.2, 0.25, 0.5]),
                Clip::NONE,
                IDENTITY,
            )
            .with_opacity(0.85)
        });
        // 8. Dashed border (full).
        list.quads.push(PaintQuad {
            radius: [10.0; 4],
            border: Border {
                widths: [3.0; 4],
                colors: [Color([0.75, 0.15, 0.65, 1.0]); 4],
                style: BorderStyle::Dashed,
            },
            ..PaintQuad::fill(
                [182.0, 108.0, 74.0, 46.0],
                Color([0.98, 0.92, 0.97, 0.8]),
                Clip::NONE,
                IDENTITY,
            )
        });
        // 9. Invisible dashed border (zero alpha, nonzero width -> plain).
        list.quads.push(PaintQuad {
            border: Border {
                widths: [3.0; 4],
                colors: [Color::TRANSPARENT; 4],
                style: BorderStyle::Dashed,
            },
            ..PaintQuad::fill(
                [246.0, 104.0, 52.0, 38.0],
                Color([0.30, 0.65, 0.75, 0.9]),
                Clip::NONE,
                IDENTITY,
            )
        });
        // Split a layer right between plain/full quads.
        list.push_layer();
        // 10. Dotted border (full) overlapping #8/#9.
        list.quads.push(PaintQuad {
            radius: [14.0; 4],
            border: Border {
                widths: [4.0; 4],
                colors: [Color([0.15, 0.35, 0.85, 0.9]); 4],
                style: BorderStyle::Dotted,
            },
            ..PaintQuad::fill(
                [215.0, 130.0, 82.0, 52.0],
                Color([0.90, 0.95, 1.0, 0.65]),
                Clip::NONE,
                IDENTITY,
            )
        });
        // 11. Radial multi-layer gradient + opacity (full).
        let rad = list.add_gradients(
            &[
                MutGradient::Radial {
                    circle: true,
                    size: MutRadialSize::ClosestSide,
                    position: MutRadialPosition::default(),
                    stops: vec![
                        stop(Color([1.0, 0.9, 0.2, 0.85]), 0.0),
                        stop(Color([1.0, 0.2, 0.1, 0.0]), 100.0),
                    ],
                },
                MutGradient::Linear {
                    direction: MutDirection::ToBottomRight,
                    stops: vec![
                        stop(Color([0.1, 0.6, 0.5, 1.0]), 0.0),
                        stop(Color([0.05, 0.2, 0.4, 1.0]), 100.0),
                    ],
                },
            ],
            [70.0, 50.0],
        );
        list.quads.push(PaintQuad {
            radius: [8.0; 4],
            gradient: rad,
            ..PaintQuad::fill(
                [16.0, 154.0, 70.0, 50.0],
                Color::TRANSPARENT,
                Clip::NONE,
                IDENTITY,
            )
            .with_opacity(0.75)
        });
        // 12. Clipped boxes: rect-only clip, rounded clip shape, nested turned clip.
        let rect_clip = Clip {
            rect: [96.0, 156.0, 48.0, 38.0],
            shape: 0,
        };
        list.quads.push(PaintQuad::fill(
            [86.0, 148.0, 70.0, 56.0],
            Color([0.90, 0.40, 0.15, 0.85]),
            rect_clip,
            IDENTITY,
        ));
        let round_clip = list.clip_to(Clip::NONE, [148.0, 154.0, 62.0, 48.0], [16.0; 4], IDENTITY);
        list.quads.push(PaintQuad {
            border: Border::uniform(3.0, Color([0.2, 0.2, 0.2, 1.0])),
            ..PaintQuad::fill(
                [140.0, 146.0, 78.0, 64.0],
                Color([0.45, 0.80, 0.55, 1.0]),
                round_clip,
                IDENTITY,
            )
        });
        let angle = 0.4_f32;
        let rot = [
            angle.cos(),
            angle.sin(),
            -angle.sin(),
            angle.cos(),
            0.0,
            0.0,
        ];
        let turned_xf = affine_about(rot, [180.0, 178.0]);
        let nested_clip = list.clip_to(round_clip, [154.0, 160.0, 50.0, 36.0], [6.0; 4], turned_xf);
        list.quads.push(PaintQuad::fill(
            [145.0, 150.0, 70.0, 55.0],
            Color([0.75, 0.25, 0.75, 0.8]),
            nested_clip,
            IDENTITY,
        ));
        // 13. Transformed boxes: rotated unrounded plain and rotated bordered plain.
        let xf_plain = affine_about([0.866, 0.5, -0.5, 0.866, 0.0, 0.0], [255.0, 50.0]);
        list.quads.push(PaintQuad::fill(
            [230.0, 32.0, 50.0, 36.0],
            Color([0.25, 0.25, 0.70, 0.75]),
            Clip::NONE,
            xf_plain,
        ));
        let xf_bordered = affine_about([0.9, -0.35, 0.35, 0.9, 0.0, 0.0], [260.0, 200.0]);
        list.quads.push(PaintQuad {
            radius: [6.0; 4],
            border: Border::uniform(2.5, Color([0.9, 0.8, 0.1, 1.0])),
            ..PaintQuad::fill(
                [232.0, 182.0, 56.0, 36.0],
                Color([0.15, 0.35, 0.45, 0.85]),
                Clip::NONE,
                xf_bordered,
            )
            .with_opacity(0.7)
        });
        // Shadows under a turned clip and transform, the second with a gradient
        // and a dashed border it does not draw.
        for (rect, xf, border, gradient) in [
            (
                [140.0, 150.0, 80.0, 60.0],
                IDENTITY,
                Border::NONE,
                Default::default(),
            ),
            (
                [158.0, 156.0, 70.0, 44.0],
                turned_xf,
                Border {
                    style: BorderStyle::Dashed,
                    ..Border::uniform(3.0, Color([0.9, 0.1, 0.1, 1.0]))
                },
                lin,
            ),
        ] {
            list.quads.push(PaintQuad {
                radius: [4.0, 9.0, 14.0, 0.0],
                shadow: Shadow {
                    sigma: 2.5,
                    reach: 7.5,
                },
                border,
                gradient,
                ..PaintQuad::fill(rect, Color([0.1, 0.0, 0.3, 0.7]), nested_clip, xf)
                    .with_opacity(0.8)
            });
        }
        // 14. Opacity group with interleaved plain + shadow + plain.
        let mark = list.begin_group();
        list.quads.push(PaintQuad {
            radius: [6.0; 4],
            shadow: Shadow {
                sigma: 3.0,
                reach: 9.0,
            },
            ..PaintQuad::fill(
                [80.0, 196.0, 68.0, 38.0],
                Color([0.0, 0.0, 0.0, 0.6]),
                Clip::NONE,
                IDENTITY,
            )
            .with_opacity(0.6)
        });
        list.quads.push(
            PaintQuad::fill(
                [90.0, 204.0, 48.0, 24.0],
                Color([0.95, 0.35, 0.45, 1.0]),
                Clip::NONE,
                IDENTITY,
            )
            .with_opacity(0.6),
        );
        list.close_group(mark, 0.6);

        list
    }

    fn render_offscreen(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        painter: &mut Painter,
        paint: &PaintList,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Vec<u8> {
        let format = crate::paint::gpu::TARGET_FORMAT;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        painter.paint(
            device,
            queue,
            FrameJob {
                dst: &view,
                paint,
                texts: &mut [],
                width_px: width,
                height_px: height,
                scale,
                texts_unchanged: true,
                timing: None,
            },
        );
        let bytes_per_row = (width * 4).div_ceil(256) * 256;
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test readback"),
            size: u64::from(bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));
        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range().unwrap();
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in data.chunks(bytes_per_row as usize).take(height as usize) {
            pixels.extend_from_slice(&row[..(width * 4) as usize]);
        }
        drop(data);
        buf.unmap();
        pixels
    }

    #[test]
    fn a_ground_box_looks_the_same_cleared_as_drawn() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (_adapter, device, queue) = pollster::block_on(crate::paint::gpu::open(
            &instance,
            wgpu::PowerPreference::LowPower,
            None,
        ))
        .expect("GPU or software adapter");
        let format = crate::paint::gpu::TARGET_FORMAT;
        let mut painter =
            Painter::prepare_with_fonts(&device, format, crate::text::fonts::bundled_fonts())();
        // 481 pixels at 1.5: a width that is no whole number.
        let area = [0.0, 0.0, 481.0 / 1.5, 361.0 / 1.5];
        let ground = PaintQuad::fill(area, Color([0.13, 0.57, 0.71, 1.0]), Clip::NONE, IDENTITY);
        let over = |under: &[PaintQuad]| {
            let mut list = interleaved_scene();
            list.quads.splice(0..0, under.iter().copied());
            for layer in &mut list.layers {
                layer[0] += under.len();
            }
            for group in &mut list.groups {
                group.from[0] += under.len();
                group.to[0] += under.len();
            }
            list
        };
        let cleared = over(&[ground]);
        // With a see-through box under it, it is not taken for the ground.
        let see_through = PaintQuad {
            bg: Color::TRANSPARENT,
            ..ground
        };
        let drawn = over(&[see_through, ground]);
        assert_eq!(hidden_ground(&cleared, area), 1);
        assert_eq!(hidden_ground(&drawn, area), 0);
        let mut render =
            |list| render_offscreen(&device, &queue, &mut painter, list, 481, 361, 1.5);
        assert!(render(&cleared) == render(&drawn), "the pixels differ");
    }

    #[test]
    fn plain_and_full_quad_pipelines_match_pixel_for_pixel() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (_adapter, device, queue) = pollster::block_on(crate::paint::gpu::open(
            &instance,
            wgpu::PowerPreference::LowPower,
            None,
        ))
        .expect("GPU or software adapter");
        let format = crate::paint::gpu::TARGET_FORMAT;
        let mut painter =
            Painter::prepare_with_fonts(&device, format, crate::text::fonts::bundled_fonts())();

        // A plain-only frame waits on no other pipeline.
        let mut plain_only = PaintList::default();
        plain_only.quads.push(PaintQuad::fill(
            [0.0, 0.0, 32.0, 32.0],
            Color([0.2, 0.4, 0.6, 1.0]),
            Clip::NONE,
            IDENTITY,
        ));
        let _ = render_offscreen(&device, &queue, &mut painter, &plain_only, 48, 48, 1.5);
        assert_eq!(
            painter.quad_pipeline.shadow_and_full_joined(),
            (false, false),
            "plain-only frame waited for another pipeline"
        );

        // A frame with a shadow waits on the shadow pipeline only.
        let mut with_shadow = plain_only;
        with_shadow.quads.push(PaintQuad {
            shadow: Shadow {
                sigma: 2.0,
                reach: 6.0,
            },
            ..with_shadow.quads[0]
        });
        let _ = render_offscreen(&device, &queue, &mut painter, &with_shadow, 48, 48, 1.5);
        assert_eq!(
            painter.quad_pipeline.shadow_and_full_joined(),
            (true, false),
            "frame with a shadow waited for the wrong pipelines"
        );

        let scene = interleaved_scene();
        let split = render_offscreen(&device, &queue, &mut painter, &scene, 480, 360, 1.5);
        assert_eq!(painter.quad_pipeline.shadow_and_full_joined(), (true, true));

        painter.quad_pipeline.set_force_full(true);
        let all_full = render_offscreen(&device, &queue, &mut painter, &scene, 480, 360, 1.5);
        let max_diff = split
            .iter()
            .zip(&all_full)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert_eq!(max_diff, 0, "max channel difference between split and full");
    }
}
