//! Glyphs: rasterized on the CPU by swash, kept in two atlas textures (one
//! channel for shapes, four for color glyphs such as emoji) and drawn as
//! instanced quads under the text's own transform and clip. A span's
//! shadow is the same glyphs again, offset, tinted and blurred.

use std::ops::Range;

use cosmic_text::{CacheKey, FontSystem, LayoutGlyph, SwashCache, SwashContent};
use etagere::{size2, AllocId, BucketedAtlasAllocator};
use rustc_hash::FxHashMap;

use super::frame::{instanced_pipeline, FrameBindings};
use super::upload::{Upload, Writer};
use crate::fabric::argb_to_color;
use crate::scene::{affine_bounds, intersect_rect, rect_is_empty, PaintList, PaintText, IDENTITY};
use crate::text::TextBlock;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    rect: [f32; 4],
    /// In atlas pixels, so it holds when the atlas grows.
    uv: [f32; 4],
    color: [f32; 4],
    clip: [f32; 4],
    is_color: u32,
    clip_shape: u32,
    xf_t: [f32; 2],
    xf: [f32; 4],
}

/// What glyphs are made with.
pub struct Resources<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub fonts: &'a mut FontSystem,
}

/// A rasterized glyph: the font's, at a size and subpixel offset.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    font: CacheKey,
    /// For a shadow, its blur in `BLUR_STEPS` of a pixel.
    shadow: Option<u16>,
}

const BLUR_STEPS: f32 = 4.0;
const MAX_SIGMA: f32 = 32.0;

/// Where a glyph is in its atlas and how it sits on the baseline.
#[derive(Clone, Copy)]
struct Glyph {
    is_color: bool,
    alloc: AllocId,
    at: [f32; 2],
    size: [f32; 2],
    /// From the pen position to the left edge, and up to the top edge.
    left: f32,
    top: f32,
    last_used: u64,
}

/// A glyph's pixels, on the way to an atlas.
struct Bitmap {
    is_color: bool,
    width: usize,
    height: usize,
    left: i32,
    top: i32,
    data: Vec<u8>,
}

/// The largest side of an atlas: 64 MB of color glyphs.
const MAX_SIDE: u32 = 4096;

struct Atlas {
    texture: wgpu::Texture,
    allocator: BucketedAtlasAllocator,
}

impl Atlas {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, side: u32) -> Self {
        Atlas {
            texture: atlas_texture(device, format, side),
            allocator: BucketedAtlasAllocator::new(size2(side as i32, side as i32)),
        }
    }

    /// Doubles the atlas, keeping what is in it where it is. False when
    /// it is as large as it may be.
    fn grow(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        let old = self.texture.width();
        let limit = device.limits().max_texture_dimension_2d.min(MAX_SIDE);
        let side = (old * 2).min(limit);
        if side <= old {
            return false;
        }
        let texture = atlas_texture(device, self.texture.format(), side);
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            self.texture.as_image_copy(),
            texture.as_image_copy(),
            self.texture.size(),
        );
        queue.submit(Some(encoder.finish()));
        self.allocator.grow(size2(side as i32, side as i32));
        self.texture = texture;
        true
    }

    /// Copies a glyph in at `at`, with the clear pixel around it that
    /// keeps its neighbours out of a filtered sample.
    fn write(&self, queue: &wgpu::Queue, at: [u32; 2], bitmap: &Bitmap) {
        let bytes = if bitmap.is_color { 4 } else { 1 };
        let (width, height) = (bitmap.width + 2, bitmap.height + 2);
        let mut padded = vec![0u8; width * height * bytes];
        for (y, row) in bitmap.data.chunks_exact(bitmap.width * bytes).enumerate() {
            let start = ((y + 1) * width + 1) * bytes;
            padded[start..start + row.len()].copy_from_slice(row);
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: at[0],
                    y: at[1],
                    z: 0,
                },
                ..self.texture.as_image_copy()
            },
            &padded,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((width * bytes) as u32),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: width as u32,
                height: height as u32,
                depth_or_array_layers: 1,
            },
        );
    }
}

fn atlas_texture(device: &wgpu::Device, format: wgpu::TextureFormat, side: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("glyph atlas"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// The atlases and what is in them.
struct GlyphStore {
    shapes: Atlas,
    colors: Atlas,
    /// None for a glyph with nothing to draw, such as a space.
    glyphs: FxHashMap<GlyphKey, Option<Glyph>>,
    swash: SwashCache,
    /// Counts the prepared frames, to tell which glyphs are in use.
    frame: u64,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    bind_group: wgpu::BindGroup,
}

impl GlyphStore {
    fn new(device: &wgpu::Device) -> Self {
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glyph atlas bgl"),
            entries: &[
                texture(0),
                texture(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glyph sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let shapes = Atlas::new(device, wgpu::TextureFormat::R8Unorm, 512);
        let colors = Atlas::new(device, wgpu::TextureFormat::Rgba8Unorm, 256);
        let bind_group = bind(device, &layout, &sampler, &shapes, &colors);
        GlyphStore {
            shapes,
            colors,
            glyphs: FxHashMap::default(),
            swash: SwashCache::new(),
            frame: 0,
            layout,
            sampler,
            bind_group,
        }
    }

    /// The glyph for `key`, rasterized into its atlas on first use.
    fn get(&mut self, with: &mut Resources<'_>, key: GlyphKey) -> Option<Glyph> {
        if let Some(known) = self.glyphs.get_mut(&key) {
            return known.as_mut().map(|glyph| {
                glyph.last_used = self.frame;
                *glyph
            });
        }
        let glyph = rasterize(&mut self.swash, with.fonts, key)
            .and_then(|bitmap| self.place(with, &bitmap));
        self.glyphs.insert(key, glyph);
        glyph
    }

    /// Finds room for a glyph: what is free, then what glyphs no longer on
    /// screen held, then a larger atlas.
    fn place(&mut self, with: &mut Resources<'_>, bitmap: &Bitmap) -> Option<Glyph> {
        let wanted = size2(bitmap.width as i32 + 2, bitmap.height as i32 + 2);
        let mut evicted = false;
        let allocation = loop {
            let atlas = if bitmap.is_color {
                &mut self.colors
            } else {
                &mut self.shapes
            };
            if let Some(allocation) = atlas.allocator.allocate(wanted) {
                break allocation;
            }
            if !evicted {
                evicted = true;
                self.evict_unused();
            } else if atlas.grow(with.device, with.queue) {
                self.bind_group = bind(
                    with.device,
                    &self.layout,
                    &self.sampler,
                    &self.shapes,
                    &self.colors,
                );
            } else {
                log::error!(
                    "text: no room in the glyph atlas for a glyph of {}x{} px",
                    bitmap.width,
                    bitmap.height
                );
                return None;
            }
        };
        let at = [allocation.rectangle.min.x, allocation.rectangle.min.y].map(|v| v as u32);
        let atlas = if bitmap.is_color {
            &self.colors
        } else {
            &self.shapes
        };
        atlas.write(with.queue, at, bitmap);
        Some(Glyph {
            is_color: bitmap.is_color,
            alloc: allocation.id,
            at: at.map(|v| v as f32 + 1.0),
            size: [bitmap.width as f32, bitmap.height as f32],
            left: bitmap.left as f32,
            top: bitmap.top as f32,
            last_used: self.frame,
        })
    }

    fn evict_unused(&mut self) {
        let (frame, shapes, colors) = (self.frame, &mut self.shapes, &mut self.colors);
        self.glyphs.retain(|_, glyph| match glyph {
            Some(glyph) if glyph.last_used == frame => true,
            Some(glyph) => {
                let atlas = if glyph.is_color {
                    &mut *colors
                } else {
                    &mut *shapes
                };
                atlas.allocator.deallocate(glyph.alloc);
                false
            }
            None => false,
        });
    }
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    shapes: &Atlas,
    colors: &Atlas,
) -> wgpu::BindGroup {
    let shapes = shapes.texture.create_view(&Default::default());
    let colors = colors.texture.create_view(&Default::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("glyph atlas bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&shapes),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&colors),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn rasterize(swash: &mut SwashCache, fonts: &mut FontSystem, key: GlyphKey) -> Option<Bitmap> {
    let image = swash.get_image_uncached(fonts, key.font)?;
    let bitmap = Bitmap {
        is_color: matches!(image.content, SwashContent::Color),
        width: image.placement.width as usize,
        height: image.placement.height as usize,
        left: image.placement.left,
        top: image.placement.top,
        data: image.data,
    };
    if bitmap.width == 0 || bitmap.height == 0 {
        return None;
    }
    Some(match key.shadow {
        Some(steps) => blurred(bitmap, f32::from(steps) / BLUR_STEPS),
        None => bitmap,
    })
}

/// A glyph's shape alone, blurred by a Gaussian and grown to hold it.
fn blurred(bitmap: Bitmap, sigma: f32) -> Bitmap {
    let reach = (sigma * 3.0).ceil() as usize;
    let (width, height) = (bitmap.width + 2 * reach, bitmap.height + 2 * reach);
    let step = if bitmap.is_color { 4 } else { 1 };
    let mut mask = vec![0.0f32; width * height];
    for (i, pixel) in bitmap.data.chunks_exact(step).enumerate() {
        let (x, y) = (i % bitmap.width, i / bitmap.width);
        mask[(y + reach) * width + x + reach] = f32::from(pixel[step - 1]);
    }
    if reach > 0 {
        let weights: Vec<f32> = (0..=2 * reach)
            .map(|i| (-(i as f32 - reach as f32).powi(2) / (2.0 * sigma * sigma)).exp())
            .collect();
        let total: f32 = weights.iter().sum();
        // Rows, then columns: a Gaussian is the product of the two.
        for (count, len, next, stride) in [(height, width, 1, width), (width, height, width, 1)] {
            for line in 0..count {
                let at = |i: usize| line * stride + i * next;
                let source: Vec<f32> = (0..len).map(|i| mask[at(i)]).collect();
                for i in 0..len {
                    let sum: f32 = weights
                        .iter()
                        .enumerate()
                        .filter_map(|(k, w)| Some(source.get((i + k).checked_sub(reach)?)? * w))
                        .sum();
                    mask[at(i)] = sum / total;
                }
            }
        }
    }
    Bitmap {
        is_color: false,
        width,
        height,
        left: bitmap.left - reach as i32,
        top: bitmap.top + reach as i32,
        data: mask.iter().map(|v| v.round() as u8).collect(),
    }
}

/// How a text's glyphs reach the screen.
struct Placement {
    /// Pixels the glyphs are rasterized with per logical pixel.
    raster: f32,
    /// What a rasterized pixel is on the screen, before the affine.
    pixel: f32,
    /// The text's origin, in rasterized pixels.
    origin: [f32; 2],
    /// Affine from rasterized glyphs to the screen.
    xf_t: [f32; 2],
    xf: [f32; 4],
    /// The affine is the identity: glyphs land on whole pixels.
    upright: bool,
}

impl Placement {
    /// Text that is only moved keeps its pixel grid. Any other transform
    /// draws the glyphs through it, from a size close above the one they
    /// show at; the sizes are quantized so that an animated scale reuses
    /// most of its glyphs.
    fn of(text: &PaintText, scale: f32) -> Self {
        let [a, b, c, d, tx, ty] = text.xf;
        let [x, y] = text.origin();
        if [a, b, c, d] == IDENTITY[..4] {
            return Placement {
                raster: scale,
                pixel: 1.0,
                origin: [(x + tx) * scale, (y + ty) * scale],
                xf_t: [0.0; 2],
                xf: [1.0, 0.0, 0.0, 1.0],
                upright: true,
            };
        }
        let shown = (a * d - b * c).abs().sqrt().clamp(0.125, 16.0);
        let size = ((shown.log2() * 8.0).ceil() / 8.0).exp2();
        Placement {
            raster: scale * size,
            pixel: 1.0 / size,
            origin: [x, y].map(|v| v * scale * size),
            xf_t: [tx * scale, ty * scale],
            xf: [a, b, c, d],
            upright: false,
        }
    }

    /// The text's box in rasterized pixels as (left, top, right, bottom),
    /// `grown` by some logical pixels.
    fn bounds(&self, text: &PaintText, grown: f32) -> [f32; 4] {
        let size = text.size;
        let x = self.origin[0] + text.scroll[0] * self.raster;
        let y = self.origin[1] + text.scroll[1] * self.raster;
        let grown = grown * self.raster;
        let edges = [
            x - grown,
            y - grown,
            x + size[0] * self.raster + grown,
            y + size[1] * self.raster + grown,
        ];
        if self.upright {
            [
                edges[0].floor(),
                edges[1].floor(),
                edges[2].ceil(),
                edges[3].ceil(),
            ]
        } else {
            edges
        }
    }
}

/// The part of a glyph inside `bounds` (left, top, right, bottom), as its
/// rect and the matching rect in the atlas.
fn crop(rect: [f32; 4], uv: [f32; 4], bounds: [f32; 4]) -> Option<([f32; 4], [f32; 4])> {
    let x0 = rect[0].max(bounds[0]);
    let y0 = rect[1].max(bounds[1]);
    let x1 = (rect[0] + rect[2]).min(bounds[2]);
    let y1 = (rect[1] + rect[3]).min(bounds[3]);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    Some((
        [x0, y0, w, h],
        [uv[0] + x0 - rect[0], uv[1] + y0 - rect[1], w, h],
    ))
}

pub struct GlyphPipeline {
    pipeline: wgpu::RenderPipeline,
    store: GlyphStore,
    instances: Vec<Instance>,
    buffer: Upload,
    /// The instances of each paint layer.
    layers: Vec<Range<u32>>,
}

impl GlyphPipeline {
    pub fn new(device: &wgpu::Device, frame: &FrameBindings, format: wgpu::TextureFormat) -> Self {
        let store = GlyphStore::new(device);
        let pipeline = instanced_pipeline(
            device,
            "text",
            include_str!("text.wgsl"),
            &[Some(&frame.layout), Some(&store.layout)],
            wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Float32x4,
                    3 => Float32x4,
                    4 => Uint32x2,
                    5 => Float32x2,
                    6 => Float32x4,
                ],
            },
            format,
        );
        GlyphPipeline {
            pipeline,
            store,
            instances: Vec::new(),
            buffer: Upload::new("glyph instances", wgpu::BufferUsages::VERTEX),
            layers: Vec::new(),
        }
    }

    /// Places every glyph of the frame's texts, which are laid out. What
    /// is prepared stays valid until the next call.
    pub fn prepare(
        &mut self,
        with: &mut Resources<'_>,
        to: &mut Writer<'_>,
        paint: &PaintList,
        texts: &[TextBlock],
        viewport: [f32; 2],
        scale: f32,
    ) {
        self.store.frame += 1;
        self.instances.clear();
        self.layers.clear();
        let surface = [0.0, 0.0, viewport[0] / scale, viewport[1] / scale];
        for layer in paint.layer_ranges() {
            let start = self.instances.len() as u32;
            let (from, to) = layer[2];
            for text in &paint.texts[from..to] {
                let visible = intersect_rect(text.clip.rect, surface);
                self.push_text(with, text, &texts[text.text_idx], visible, scale);
            }
            self.layers.push(start..self.instances.len() as u32);
        }
        self.buffer.write(to, &self.instances);
    }

    /// `visible` is the part of the surface the text may show in.
    fn push_text(
        &mut self,
        with: &mut Resources<'_>,
        text: &PaintText,
        block: &TextBlock,
        visible: [f32; 4],
        scale: f32,
    ) {
        let reach = block.shadow_reach().unwrap_or(0.0);
        let ([x, y], [w, h]) = (text.pos, text.size);
        let grown = [x - reach, y - reach, w + 2.0 * reach, h + 2.0 * reach];
        let shown = intersect_rect(affine_bounds(text.xf, grown), visible);
        if rect_is_empty(shown) || text.opacity <= 0.0 {
            return;
        }
        let place = Placement::of(text, scale);
        let clip = text.clip.rect.map(|v| v * scale);
        let mut push = |glyph: &LayoutGlyph,
                        // The line's own shift, and its baseline.
                        [shift, line_y]: [f32; 2],
                        shadow: Option<(u16, [f32; 2])>,
                        color: [f32; 4],
                        bounds: [f32; 4]| {
            let offset = shadow.map_or([0.0; 2], |(_, offset)| offset);
            let physical = glyph.physical(
                (
                    place.origin[0] + (shift + offset[0]) * place.raster,
                    place.origin[1] + offset[1] * place.raster,
                ),
                place.raster,
            );
            let key = GlyphKey {
                font: physical.cache_key,
                shadow: shadow.map(|(blur, _)| blur),
            };
            let Some(glyph) = self.store.get(with, key) else {
                return;
            };
            let rect = [
                physical.x as f32 + glyph.left,
                (line_y * place.raster).round() + physical.y as f32 - glyph.top,
                glyph.size[0],
                glyph.size[1],
            ];
            let uv = [glyph.at[0], glyph.at[1], glyph.size[0], glyph.size[1]];
            let Some((rect, uv)) = crop(rect, uv, bounds) else {
                return;
            };
            self.instances.push(Instance {
                rect: rect.map(|v| v * place.pixel),
                uv,
                color,
                clip,
                is_color: glyph.is_color.into(),
                clip_shape: text.clip.shape,
                xf_t: place.xf_t,
                xf: place.xf,
            });
        };
        // Long text is mostly out of view; upright, whole lines can be
        // left out by their height alone.
        let top = text.origin()[1] + text.xf[5];
        let in_view = |line: &cosmic_text::LayoutRun<'_>| {
            !place.upright
                || (top + line.line_top - reach - line.line_height <= shown[1] + shown[3]
                    && top + line.line_top + 2.0 * line.line_height + reach >= shown[1])
        };
        // Shadows lie under all of the text's glyphs.
        if block.shadow_reach().is_some() {
            let bounds = place.bounds(text, reach);
            for line in block.visible_lines().filter(in_view) {
                let pen = [block.line_shift(&line), line.line_y];
                for glyph in line.glyphs {
                    let Some(shadow) = block.run(glyph).and_then(|run| run.shadow) else {
                        continue;
                    };
                    let Some(color) = argb_to_color(shadow.argb) else {
                        continue;
                    };
                    // A blur radius is two standard deviations, as in CSS.
                    let sigma = (shadow.radius * place.raster / 2.0).clamp(0.0, MAX_SIGMA);
                    let blur = (sigma * BLUR_STEPS).round() as u16;
                    push(
                        glyph,
                        pen,
                        Some((blur, shadow.offset)),
                        color.faded(text.opacity).0,
                        bounds,
                    );
                }
            }
        }
        let bounds = place.bounds(text, 0.0);
        for line in block.visible_lines().filter(in_view) {
            let pen = [block.line_shift(&line), line.line_y];
            for glyphs in line.glyphs.chunk_by(|a, b| a.metadata == b.metadata) {
                let run = block.run(&glyphs[0]);
                if run.is_some_and(|run| run.attachment.is_some()) {
                    // The view draws itself.
                    continue;
                }
                let color = block.run_color(run);
                let color = color.faded(text.opacity).0;
                for glyph in glyphs {
                    push(glyph, pen, None, color, bounds);
                }
            }
        }
    }

    /// Draws one paint layer's text. The caller has set the frame's bind
    /// group.
    pub fn render_layer(&self, pass: &mut wgpu::RenderPass<'_>, layer: usize) {
        let (Some(range), Some(buffer)) = (self.layers.get(layer), self.buffer.buffer()) else {
            return;
        };
        if range.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &self.store.bind_group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..4, range.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Clip;

    fn text(xf: [f32; 6]) -> PaintText {
        PaintText {
            text_idx: 0,
            pos: [10.0, 20.0],
            size: [30.5, 12.0],
            scroll: [0.0; 2],
            opacity: 1.0,
            shadow_reach: None,
            clip: Clip::NONE,
            xf,
        }
    }

    #[test]
    fn moved_text_keeps_its_pixel_grid() {
        let mut text = text([1.0, 0.0, 0.0, 1.0, 3.0, -1.0]);
        text.size[0] = 30.25;
        let place = Placement::of(&text, 2.0);
        assert!(place.upright);
        assert_eq!((place.raster, place.origin), (2.0, [26.0, 38.0]));
        let bounds = place.bounds(&text, 0.0);
        assert_eq!(bounds, [26.0, 38.0, 87.0, 62.0], "whole pixels");

        text.scroll = [4.0, 1.0];
        let place = Placement::of(&text, 2.0);
        assert_eq!(place.origin, [18.0, 36.0]);
        assert_eq!(place.bounds(&text, 0.0), bounds, "the box stays");
    }

    #[test]
    fn turned_text_is_drawn_through_its_affine() {
        // A quarter turn at three times the size.
        let xf = [0.0, 3.0, -3.0, 0.0, 5.0, 6.0];
        let place = Placement::of(&text(xf), 2.0);
        assert!(!place.upright);
        let size = place.raster / 2.0;
        assert!((3.0..3.3).contains(&size), "rasterized at {size}x");
        // The origin still lands where the affine puts the text's.
        let local = place.origin.map(|v| v * place.pixel);
        let [a, b, c, d] = place.xf;
        let at = |xf, [x, y]: [f32; 2]| affine_bounds(xf, [x, y, 0.0, 0.0]);
        let screen = at([a, b, c, d, place.xf_t[0], place.xf_t[1]], local);
        let expected = at(xf, [10.0, 20.0]).map(|v| v * 2.0);
        assert!((screen[0] - expected[0]).abs() < 1e-3);
        assert!((screen[1] - expected[1]).abs() < 1e-3);
    }

    #[test]
    fn a_glyph_is_cut_at_the_text_box() {
        let (rect, uv) = crop(
            [8.0, 0.0, 10.0, 10.0],
            [100.0, 50.0, 10.0, 10.0],
            [10.0, 0.0, 15.0, 4.0],
        )
        .unwrap();
        assert_eq!(rect, [10.0, 0.0, 5.0, 4.0]);
        assert_eq!(uv, [102.0, 50.0, 5.0, 4.0]);
        assert!(crop([0.0, 0.0, 5.0, 5.0], [0.0; 4], [6.0, 0.0, 9.0, 9.0]).is_none());
    }

    #[test]
    fn a_blur_spreads_a_shape_without_losing_any_of_it() {
        let dot = Bitmap {
            is_color: false,
            width: 5,
            height: 5,
            left: 3,
            top: 9,
            data: vec![255; 25],
        };
        let soft = blurred(dot, 2.0);
        assert_eq!((soft.width, soft.height), (17, 17));
        assert_eq!((soft.left, soft.top), (-3, 15));
        let sum: u32 = soft.data.iter().map(|v| u32::from(*v)).sum();
        assert!((sum as f32 / (25.0 * 255.0) - 1.0).abs() < 0.03, "{sum}");
        let center = soft.data[8 * 17 + 8];
        assert!(soft.data.iter().all(|v| *v <= center));
        assert_eq!(soft.data[0], 0, "faded out at the edge");
    }

    #[test]
    fn a_color_glyph_casts_its_shape() {
        let emoji = Bitmap {
            is_color: true,
            width: 2,
            height: 1,
            left: 0,
            top: 1,
            data: vec![10, 20, 30, 255, 10, 20, 30, 0],
        };
        let shape = blurred(emoji, 0.0);
        assert!(!shape.is_color);
        assert_eq!(shape.data, [255, 0]);
    }
}
