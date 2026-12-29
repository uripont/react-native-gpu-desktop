//! The instanced image draw pipeline: resize-mode geometry (RN's
//! resizeMode semantics as destination rect and UVs), per-frame instance
//! upload, and the per-layer draws. Textures come from the `ImageStore`
//! registry in `images/mod.rs`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use cosmic_text::fontdb::Database;

use super::events::LoadEvents;
use super::{Entry, ImageEvent, ImageStore, Status};
use crate::paint::frame::{instanced_pipeline, FrameBindings};
use crate::paint::upload::{Upload, Writer};
use crate::scene::{ImageSource, PaintImage};

// ---------- Resize-mode geometry ----------

/// RN resizeMode semantics -> (dst rect, uv origin, uv size), all in
/// logical pixels / normalized texture coordinates. The natural size of
/// the image is its pixel size taken at scale 1.
fn place(mode: u8, frame: [f32; 4], iw: f32, ih: f32) -> ([f32; 4], [f32; 2], [f32; 2]) {
    let [x, y, w, h] = frame;
    let full = ([x, y, w, h], [0.0, 0.0], [1.0, 1.0]);
    match mode {
        // cover: fill the frame, crop the overflowing axis via UVs.
        0 => {
            let s = (w / iw).max(h / ih);
            let uw = (w / (iw * s)).min(1.0);
            let vh = (h / (ih * s)).min(1.0);
            ([x, y, w, h], [(1.0 - uw) * 0.5, (1.0 - vh) * 0.5], [uw, vh])
        }
        // contain letterboxes inside the frame; center does the same but
        // never scales up (CENTER_INSIDE on Android; iOS decodes a larger
        // image down to what fits).
        1 | 3 => {
            let fit = (w / iw).min(h / ih);
            let s = if mode == 3 { fit.min(1.0) } else { fit };
            let (dw, dh) = (iw * s, ih * s);
            (
                [x + (w - dw) * 0.5, y + (h - dh) * 0.5, dw, dh],
                [0.0, 0.0],
                [1.0, 1.0],
            )
        }
        // stretch: fill, distorting aspect.
        2 => full,
        // none: natural size from the top-left corner, cropped by the
        // frame (UIViewContentModeTopLeft).
        5 => {
            let (dw, dh) = (iw.min(w), ih.min(h));
            ([x, y, dw, dh], [0.0, 0.0], [dw / iw, dh / ih])
        }
        // repeat: tile from the top-left at natural size, but scale the
        // tile down uniformly first when the image does not fit the
        // frame (RN's documented behavior). Without that step a source
        // larger than its frame produced uv extents well under 1 and
        // painted one magnified corner instead of a tiling.
        4 => {
            let s = (w / iw).min(h / ih).min(1.0);
            let (tw, th) = (iw * s, ih * s);
            ([x, y, w, h], [0.0, 0.0], [w / tw, h / th])
        }
        _ => full,
    }
}

// ---------- Pipeline ----------

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    /// Where the pixels go, and the view's box, which has the radii.
    rect: [f32; 4],
    frame: [f32; 4],
    radius: [f32; 4],
    uv: [f32; 4],
    tint: [f32; 4],
    clip: [f32; 4],
    opacity: f32,
    clip_shape: u32,
    xf_t: [f32; 2],
    xf: [f32; 4],
    /// 1 when the texture samples as linear light.
    linear: u32,
}

/// One draw per image: instance index + which sampler variant.
struct Draw {
    src: Arc<ImageSource>,
    repeat: bool,
    /// Paint layer (see PaintList::layers).
    layer: u32,
}

pub struct ImagePipeline {
    store: ImageStore,
    pipeline: wgpu::RenderPipeline,
    instances: Upload,
    draws: Vec<Draw>,
    events: LoadEvents,
}

impl ImagePipeline {
    pub fn new(device: &wgpu::Device, frame: &FrameBindings, format: wgpu::TextureFormat) -> Self {
        let store = ImageStore::new(device);
        let pipeline = instanced_pipeline(
            device,
            "images",
            include_str!("image.wgsl"),
            &[Some(&frame.layout), Some(&store.layout)],
            wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Float32x4,
                    3 => Float32x4,
                    4 => Float32x4,
                    5 => Float32x4,
                    6 => Float32,
                    7 => Uint32,
                    8 => Float32x2,
                    9 => Float32x4,
                    10 => Uint32,
                ],
            },
            format,
        );

        Self {
            store,
            pipeline,
            instances: Upload::new("image instances", wgpu::BufferUsages::VERTEX),
            draws: Vec::new(),
            events: LoadEvents::default(),
        }
    }

    pub fn remove_dynamic_texture(&mut self, key: &str) {
        self.store.entries.remove(&ImageSource::plain(key));
    }

    pub fn put_texture(&mut self, device: &wgpu::Device, key: &str, texture: &wgpu::Texture) {
        self.store.put_texture(device, key, texture);
    }

    /// Let images that load on another thread ask for a frame.
    pub fn set_host(&mut self, host: crate::native::Host) {
        self.store.host = Some(host);
    }

    /// The fonts SVG text is shaped with.
    pub fn set_fonts(&mut self, fonts: Arc<Database>) {
        self.store.fonts = fonts;
    }

    /// Take in the images that finished loading and move the animations on
    /// screen along. True when what is on screen changed.
    pub fn receive(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        self.store.receive(device, queue)
    }

    /// Hold every animation on its first frame, as headless screenshots need.
    pub fn hold_first_frames(&mut self) {
        self.store.animate = false;
    }

    /// When the next frame of an animation on screen is due, if any.
    pub fn next_frame_due(&self, now: Instant) -> Option<Instant> {
        self.store.next_frame_due(now)
    }

    /// Whether an image of the last frame is still on its way.
    pub fn loading(&self) -> bool {
        self.store.loading()
    }

    /// What happened to the images of `<Image>` views since the last call;
    /// `mounted` tells which views still exist.
    pub fn take_events(&mut self, mounted: impl Fn(i32) -> bool) -> Vec<ImageEvent> {
        self.events.take(mounted)
    }

    pub fn prepare(
        &mut self,
        to: &mut Writer<'_>,
        queue: &wgpu::Queue,
        list_images: &[PaintImage],
        layer_starts: &[usize],
        scale: f32,
    ) {
        self.store.frame += 1;
        self.store.scale = scale;
        self.draws.clear();
        if list_images.is_empty() {
            self.store.trim();
            return;
        }
        // Layer of a list image by its index.
        let layer_of =
            |idx: usize| -> u32 { layer_starts.iter().take_while(|&&s| s <= idx).count() as u32 };
        let images = list_images
            .iter()
            .enumerate()
            .map(|(i, img)| (layer_of(i), img));
        let mut instances: Vec<Instance> = Vec::with_capacity(list_images.len());
        // The views that show one SVG share its texture, which is as sharp as
        // the largest of them needs.
        let mut svg_scales: HashMap<&Arc<ImageSource>, f32> = HashMap::new();
        for (layer, img) in images {
            let Some(status) = self.store.resolve(to.device, queue, &img.src) else {
                continue;
            };
            if let Some(tag) = img.tag {
                self.events.met(tag, &img.src, &status);
            }
            let Status::Ready(iw, ih) = status else {
                continue;
            };
            let (dst, uv_origin, uv_size) = place(img.resize_mode, img.rect, iw, ih);
            // Device pixels per CSS px along the image's larger side as it is
            // drawn.
            if self.store.is_svg(&img.src) {
                let drawn = (dst[2] / (uv_size[0] * iw)).max(dst[3] / (uv_size[1] * ih)) * scale;
                let largest = svg_scales.entry(&img.src).or_default();
                *largest = drawn.max(*largest);
            }
            let a = ((img.tint >> 24) & 0xff) as f32 / 255.0;
            let tint = [
                ((img.tint >> 16) & 0xff) as f32 / 255.0,
                ((img.tint >> 8) & 0xff) as f32 / 255.0,
                (img.tint & 0xff) as f32 / 255.0,
                a,
            ];
            let scaled = |v: [f32; 4]| v.map(|c| c * scale);
            instances.push(Instance {
                rect: scaled(dst),
                frame: scaled(img.rect),
                radius: scaled(img.radius),
                uv: [uv_origin[0], uv_origin[1], uv_size[0], uv_size[1]],
                tint,
                clip: scaled(img.clip.rect),
                opacity: img.opacity,
                clip_shape: img.clip.shape,
                xf_t: [img.xf[4] * scale, img.xf[5] * scale],
                xf: [img.xf[0], img.xf[1], img.xf[2], img.xf[3]],
                linear: u32::from(self.store.is_linear(&img.src)),
            });
            self.draws.push(Draw {
                src: img.src.clone(),
                repeat: img.resize_mode == 4,
                layer,
            });
        }
        for (src, scale) in svg_scales {
            self.store.redraw_svg(to.device, src, scale);
        }
        self.store.trim();
        self.instances.write(to, &instances);
    }

    /// Draw the images of one paint layer. The caller has set the frame's
    /// bind group.
    pub fn render_layer(&self, pass: &mut wgpu::RenderPass<'_>, layer: u32) {
        let Some(buf) = self.instances.buffer() else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, buf.slice(..));
        for (i, draw) in self.draws.iter().enumerate() {
            if draw.layer != layer {
                continue;
            }
            let Some(Entry::Ready { clamp, repeat, .. }) = self.store.entries.get(&draw.src) else {
                continue;
            };
            pass.set_bind_group(1, if draw.repeat { repeat } else { clamp }, &[]);
            pass.draw(0..4, i as u32..i as u32 + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    #[test]
    fn stretch_fills_the_frame() {
        let (dst, uv, size) = place(2, [10.0, 20.0, 100.0, 50.0], 200.0, 100.0);
        assert!(close(dst, [10.0, 20.0, 100.0, 50.0]));
        assert_eq!((uv, size), ([0.0, 0.0], [1.0, 1.0]));
    }

    #[test]
    fn contain_letterboxes_inside_the_frame() {
        // 200x100 into 100x100: scaled to 100x50, centred vertically.
        let (dst, _, _) = place(1, [0.0, 0.0, 100.0, 100.0], 200.0, 100.0);
        assert!(close(dst, [0.0, 25.0, 100.0, 50.0]));
    }

    #[test]
    fn cover_crops_the_overflowing_axis_via_uv() {
        // 200x100 covering 100x100: full height, the middle half of the width.
        let (dst, uv, size) = place(0, [0.0, 0.0, 100.0, 100.0], 200.0, 100.0);
        assert!(close(dst, [0.0, 0.0, 100.0, 100.0]));
        assert!(close(
            [uv[0], uv[1], size[0], size[1]],
            [0.25, 0.0, 0.5, 1.0]
        ));
    }

    #[test]
    fn center_never_scales_a_small_image_up() {
        let (dst, uv, size) = place(3, [0.0, 0.0, 100.0, 100.0], 40.0, 20.0);
        assert!(close(dst, [30.0, 40.0, 40.0, 20.0]));
        assert!(close(
            [uv[0], uv[1], size[0], size[1]],
            [0.0, 0.0, 1.0, 1.0]
        ));
    }

    #[test]
    fn center_scales_a_large_image_down_to_fit() {
        let (dst, uv, size) = place(3, [0.0, 0.0, 100.0, 50.0], 300.0, 300.0);
        assert!(close(dst, [25.0, 0.0, 50.0, 50.0]));
        assert_eq!((uv, size), ([0.0, 0.0], [1.0, 1.0]));
    }

    #[test]
    fn none_crops_from_the_top_left_at_natural_size() {
        let (dst, uv, size) = place(5, [10.0, 0.0, 100.0, 100.0], 200.0, 50.0);
        assert!(close(dst, [10.0, 0.0, 100.0, 50.0]));
        assert_eq!((uv, size), ([0.0, 0.0], [0.5, 1.0]));
    }

    #[test]
    fn repeat_tiles_at_natural_size_when_it_fits() {
        let (_, _, size) = place(4, [0.0, 0.0, 100.0, 100.0], 50.0, 50.0);
        assert!(close([size[0], size[1], 0.0, 0.0], [2.0, 2.0, 0.0, 0.0]));
    }

    #[test]
    fn repeat_scales_the_tile_down_to_fit_the_frame() {
        // A 400px tile in a 100px frame shrinks to 100px: one tile per frame.
        let (_, _, size) = place(4, [0.0, 0.0, 100.0, 100.0], 400.0, 400.0);
        assert!(close([size[0], size[1], 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]));
    }
}
