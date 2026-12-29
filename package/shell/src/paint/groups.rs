//! Opacity groups on the GPU. The layers of a group (see
//! `PaintList::groups`) are drawn apart, onto a clear ground, as if on a
//! surface of their own; the result is then laid over what is around the
//! group, with the group's opacity. Groups inside groups work the same way,
//! a level further in.
//!
//! What is drawn apart holds what the pipelines draw into a target: colors
//! with their alpha multiplied in, since a blend over clear is that. So it
//! is composited as premultiplied, and a group at full opacity comes out as
//! what the layers would have drawn directly.
//!
//! A mask is a group that is laid over differently: instead of adding its
//! colors it scales what the group around it has so far by its alpha.
//!
//! The groups of a level share one texture, its sheet, and as many of them
//! as fit are drawn in one pass. When it is full, what they are laid over
//! is drawn up to there, and the sheet is used again for the ones that
//! follow. So the memory has a limit however many groups there are.

use std::ops::Range;
use std::time::{Duration, Instant};

use wgpu::util::DeviceExt;

use super::frame::{blended_pipeline, FrameBindings, PassView};
use crate::scene::{intersect_rect, PaintList};

/// How long a sheet that is much larger than the frames need is kept.
const KEEP: Duration = Duration::from_secs(1);
/// Sheets come in multiples of this many pixels, so that groups that grow
/// or shrink a little keep theirs.
const GRAIN: u32 = 64;
/// A sheet this many times as large as needed is too large.
const WASTE: u64 = 4;
/// A sheet grows to this many times the surface's width and height before
/// it is used more than once in a frame.
const SPAN: u32 = 2;

/// One group laid over what is around it, as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    /// Where it lands on the surface, in device pixels.
    rect: [f32; 4],
    /// Where its top left is in the sheet.
    at: [f32; 2],
    opacity: f32,
}

/// The texture that the groups of one level are drawn into.
struct Sheet {
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    size: [u32; 2],
    /// When a frame last needed one about this large.
    filled: Instant,
}

/// A group of the frame.
struct Node {
    /// Its layers, as in `PaintList::layer_span`.
    span: Range<usize>,
    /// The groups directly inside it, in layer order.
    children: Vec<usize>,
    mask: bool,
    /// How many groups deep it is, 1 for one that is in no other.
    level: usize,
    /// The part of the surface it is drawn into, in device pixels, if any
    /// of it shows.
    region: Option<[u32; 4]>,
    /// Where the region's top left is in the sheet.
    at: [u32; 2],
}

/// One thing a pass draws.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Draw {
    /// What follows belongs to this group, or for none to the surface.
    Within(Option<usize>),
    /// A layer of the paint list.
    Layer(usize),
    /// A group that has been drawn, laid over.
    Group(usize),
}

/// One render pass of the frame.
#[derive(Debug, PartialEq)]
struct Pass {
    /// 0 for the surface, otherwise the level of the sheet.
    level: usize,
    /// It starts from a clear target, rather than going on with it.
    clear: bool,
    draws: Vec<Draw>,
}

/// How the frame is drawn: its passes, in order.
#[derive(Default)]
pub struct Plan {
    nodes: Vec<Node>,
    passes: Vec<Pass>,
    /// The size of each level's sheet, from level 1.
    sheets: Vec<[u32; 2]>,
}

pub struct Groups {
    pipeline: wgpu::RenderPipeline,
    mask_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    /// From level 1.
    sheets: Vec<Sheet>,
    instances: Option<wgpu::Buffer>,
}

/// The part of `bounds` (logical pixels on the surface) that a group is
/// drawn into, in device pixels within `within`.
fn pixel_region(bounds: [f32; 4], scale: f32, within: [u32; 4]) -> Option<[u32; 4]> {
    let [x, y, w, h] = bounds.map(|v| v * scale);
    // A pixel more on every side, for an edge that fades out past the bounds.
    let wanted = [
        x.floor() - 1.0,
        y.floor() - 1.0,
        (x + w).ceil() - x.floor() + 2.0,
        (y + h).ceil() - y.floor() + 2.0,
    ];
    let [x, y, w, h] = intersect_rect(wanted, within.map(|v| v as f32));
    (w >= 1.0 && h >= 1.0).then(|| [x, y, w, h].map(|v| v as u32))
}

fn area(size: [u32; 2]) -> u64 {
    u64::from(size[0]) * u64::from(size[1])
}

/// Places rects on a sheet in rows, in the order they come.
#[derive(Default)]
struct Rows {
    size: [u32; 2],
    /// Where the next rect goes, and the height of the row it is in.
    next: [u32; 2],
    height: u32,
}

impl Rows {
    fn new(size: [u32; 2]) -> Self {
        Rows {
            size,
            ..Rows::default()
        }
    }

    fn place(&mut self, [w, h]: [u32; 2]) -> Option<[u32; 2]> {
        let mut row = (self.next, self.height);
        if row.0[0] + w > self.size[0] {
            row = ([0, self.next[1] + self.height], 0);
        }
        let ([x, y], height) = row;
        if x + w > self.size[0] || y + h > self.size[1] {
            return None;
        }
        self.next = [x + w, y];
        self.height = height.max(h);
        Some([x, y])
    }
}

/// The size of a sheet for groups of these sizes: all of them when they
/// fit within `most`, and always the largest.
fn sheet_size(groups: &[[u32; 2]], most: [u32; 2]) -> [u32; 2] {
    let grained = |v: u32| v.div_ceil(GRAIN) * GRAIN;
    let largest = groups
        .iter()
        .fold([0; 2], |a, g| [a[0].max(g[0]), a[1].max(g[1])]);
    let total: u64 = groups.iter().map(|g| area(*g)).sum();
    let mut size = [0, 1].map(|i| grained(largest[i]).min(most[i]));
    loop {
        let mut rows = Rows::new(size);
        if groups.iter().all(|g| rows.place(*g).is_some()) {
            return size;
        }
        // The shorter side grows, by about what is missing.
        let side = usize::from(size[1] < size[0]);
        let side = if size[side] < most[side] {
            side
        } else {
            1 - side
        };
        if size[side] >= most[side] {
            return size;
        }
        let missing = total.saturating_sub(area(size)) / u64::from(size[1 - side]);
        let step = (missing as u32 / 2).max(GRAIN);
        size[side] = grained(size[side] + step).min(most[side]);
    }
}

/// Puts the passes of a frame in order.
struct Scheduler<'a> {
    nodes: &'a mut [Node],
    sheets: &'a [[u32; 2]],
    passes: Vec<Pass>,
}

impl Scheduler<'_> {
    /// Draws `parts`, which are groups of one level or for none the surface,
    /// each with its layers and the groups among them, into the target of
    /// `level`.
    fn draw(&mut self, level: usize, parts: &[(Option<usize>, Range<usize>, Vec<usize>)]) {
        let mut rows = Rows::new(self.sheets.get(level).copied().unwrap_or_default());
        let mut waiting = Vec::new();
        let mut pass = Pass {
            level,
            clear: true,
            draws: Vec::new(),
        };
        for (part, layers, groups) in parts {
            pass.draws.push(Draw::Within(*part));
            let mut next = layers.start;
            for &g in groups {
                let span = self.nodes[g].span.clone();
                pass.draws.extend((next..span.start).map(Draw::Layer));
                next = next.max(span.end);
                let Some([_, _, w, h]) = self.nodes[g].region else {
                    continue;
                };
                let at = rows.place([w, h]).or_else(|| {
                    // Full: draw what is on the sheet and lay it over, then
                    // start the sheet again.
                    self.fill(level + 1, &std::mem::take(&mut waiting));
                    let rest = Pass {
                        level,
                        clear: false,
                        draws: vec![Draw::Within(*part)],
                    };
                    self.passes.push(std::mem::replace(&mut pass, rest));
                    rows = Rows::new(rows.size);
                    rows.place([w, h])
                });
                let Some(at) = at else {
                    // Every sheet holds the largest group of its level.
                    continue;
                };
                self.nodes[g].at = at;
                waiting.push(g);
                pass.draws.push(Draw::Group(g));
            }
            pass.draws.extend((next..layers.end).map(Draw::Layer));
        }
        self.fill(level + 1, &waiting);
        self.passes.push(pass);
    }

    /// Draws groups onto the sheet of their level.
    fn fill(&mut self, level: usize, groups: &[usize]) {
        if groups.is_empty() {
            return;
        }
        let parts: Vec<_> = groups
            .iter()
            .map(|&g| {
                let node = &self.nodes[g];
                (Some(g), node.span.clone(), node.children.clone())
            })
            .collect();
        self.draw(level, &parts);
    }
}

impl Plan {
    /// For a surface of `size`, with textures of at most `limit` a side.
    fn new(paint: &PaintList, scale: f32, size: [u32; 2], limit: u32) -> Self {
        let count = paint.groups.len();
        let mut nodes: Vec<Node> = paint
            .groups
            .iter()
            .map(|group| Node {
                span: paint.layer_span(group),
                children: Vec::new(),
                mask: group.mask,
                level: 1,
                region: None,
                at: [0; 2],
            })
            .collect();
        // The nearest group after one that holds its layers is what it is
        // part of. Outermost first, since each is drawn within its parent.
        let mut roots = Vec::new();
        let mut parents = vec![None; count];
        for g in 0..count {
            let span = nodes[g].span.clone();
            parents[g] = (g + 1..count)
                .find(|&p| nodes[p].span.start <= span.start && span.end <= nodes[p].span.end);
            match parents[g] {
                Some(p) => nodes[p].children.push(g),
                None => roots.push(g),
            }
        }
        let mut levels: Vec<Vec<[u32; 2]>> = Vec::new();
        for g in (0..count).rev() {
            let within = match parents[g] {
                Some(p) => {
                    nodes[g].level = nodes[p].level + 1;
                    nodes[p].region
                }
                None => Some([0, 0, size[0], size[1]]),
            };
            nodes[g].region =
                within.and_then(|within| pixel_region(paint.groups[g].bounds, scale, within));
            if let Some([_, _, w, h]) = nodes[g].region {
                let level = nodes[g].level;
                levels.resize(levels.len().max(level), Vec::new());
                levels[level - 1].push([w, h]);
            }
        }
        let most = size.map(|side| (side * SPAN).min(limit));
        let sheets: Vec<[u32; 2]> = levels.iter().map(|l| sheet_size(l, most)).collect();
        let mut scheduler = Scheduler {
            nodes: &mut nodes,
            sheets: &sheets,
            passes: Vec::new(),
        };
        scheduler.draw(0, &[(None, 0..paint.layer_ranges().len(), roots)]);
        let passes = scheduler.passes;
        Plan {
            nodes,
            passes,
            sheets,
        }
    }
}

impl Groups {
    pub fn new(device: &wgpu::Device, frame: &FrameBindings, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("group bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline = |label: &str, blend: wgpu::BlendState| {
            blended_pipeline(
                device,
                label,
                include_str!("group.wgsl"),
                &[Some(&frame.layout), Some(&layout)],
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2, 2 => Float32],
                },
                (format, blend),
            )
        };
        let keep_covered = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::SrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let mask = wgpu::BlendState {
            color: keep_covered,
            alpha: keep_covered,
        };
        Groups {
            pipeline: pipeline("groups", wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            mask_pipeline: pipeline("group masks", mask),
            layout,
            format,
            sheets: Vec::new(),
            instances: None,
        }
    }

    /// Decide how the frame is drawn on a surface of `size`: where each
    /// group goes, and the passes.
    pub fn plan(
        &mut self,
        device: &wgpu::Device,
        paint: &PaintList,
        scale: f32,
        size: [u32; 2],
    ) -> Plan {
        let limit = device.limits().max_texture_dimension_2d;
        let plan = Plan::new(paint, scale, size, limit);
        // The sheets no longer needed go at once: when nothing else changes
        // there is no later frame that would do it.
        self.sheets.truncate(plan.sheets.len());
        for (i, &wanted) in plan.sheets.iter().enumerate() {
            match self.sheets.get_mut(i) {
                Some(sheet) => {
                    let holds = |size: [u32; 2]| size[0] >= wanted[0] && size[1] >= wanted[1];
                    if area(sheet.size) <= area(wanted) * WASTE {
                        sheet.filled = Instant::now();
                    }
                    if !holds(sheet.size) || sheet.filled.elapsed() > KEEP {
                        self.sheets[i] = self.new_sheet(device, wanted);
                    }
                }
                None => self.sheets.push(self.new_sheet(device, wanted)),
            }
        }
        let instances: Vec<Instance> = plan
            .nodes
            .iter()
            .zip(&paint.groups)
            .map(|(node, group)| Instance {
                rect: node.region.unwrap_or_default().map(|v| v as f32),
                at: node.at.map(|v| v as f32),
                opacity: group.opacity,
            })
            .collect();
        self.instances = (!instances.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("group instances"),
                contents: bytemuck::cast_slice(&instances),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
        plan
    }

    /// What the groups are drawn into: view `g + 1` of the frame is group
    /// `g`'s, after the surface's.
    pub fn views(&self, plan: &Plan) -> Vec<PassView> {
        plan.nodes
            .iter()
            .map(|node| {
                let (Some([x, y, ..]), Some(sheet)) =
                    (node.region, self.sheets.get(node.level - 1))
                else {
                    return PassView::default();
                };
                PassView {
                    viewport: sheet.size.map(|v| v as f32),
                    origin: [x as f32 - node.at[0] as f32, y as f32 - node.at[1] as f32],
                }
            })
            .collect()
    }

    fn new_sheet(&self, device: &wgpu::Device, size: [u32; 2]) -> Sheet {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("groups"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("groups bg"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        Sheet {
            view,
            bind_group,
            size,
            filled: Instant::now(),
        }
    }

    /// Draw the frame into `dst`, a surface of `size` that starts out as
    /// `ground`. `layer` draws one layer of the paint list.
    pub fn encode<F>(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        plan: &Plan,
        bindings: &FrameBindings,
        (dst, size, ground): (&wgpu::TextureView, [u32; 2], wgpu::Color),
        mut layer: F,
    ) where
        F: FnMut(&mut wgpu::RenderPass<'_>, usize),
    {
        for planned in &plan.passes {
            let (view, ground) = match planned.level {
                0 => (dst, ground),
                level => (&self.sheets[level - 1].view, wgpu::Color::TRANSPARENT),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("paint"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: match planned.clear {
                            true => wgpu::LoadOp::Clear(ground),
                            false => wgpu::LoadOp::Load,
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for draw in &planned.draws {
                match *draw {
                    Draw::Within(None) => {
                        pass.set_scissor_rect(0, 0, size[0], size[1]);
                        bindings.bind(&mut pass, 0);
                    }
                    Draw::Within(Some(g)) => {
                        let node = &plan.nodes[g];
                        let [_, _, w, h] = node.region.unwrap_or_default();
                        pass.set_scissor_rect(node.at[0], node.at[1], w, h);
                        bindings.bind(&mut pass, g + 1);
                    }
                    Draw::Layer(i) => layer(&mut pass, i),
                    Draw::Group(g) => self.lay_over(&mut pass, &plan.nodes[g], g),
                }
            }
        }
    }

    /// Lay group `g`, drawn already, over what the pass has drawn.
    fn lay_over(&self, pass: &mut wgpu::RenderPass<'_>, node: &Node, g: usize) {
        let Some(instances) = &self.instances else {
            return;
        };
        pass.set_pipeline(if node.mask {
            &self.mask_pipeline
        } else {
            &self.pipeline
        });
        pass.set_bind_group(1, &self.sheets[node.level - 1].bind_group, &[]);
        pass.set_vertex_buffer(0, instances.slice(..));
        pass.draw(0..4, g as u32..g as u32 + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_snaps_outwards_with_a_pixel_to_spare() {
        assert_eq!(
            pixel_region([10.2, 10.7, 20.0, 20.0], 1.0, [0, 0, 100, 100]),
            Some([9, 9, 23, 23])
        );
    }

    #[test]
    fn a_region_follows_the_scale_and_stops_at_what_is_painted() {
        // At 2x the bounds are 180..280; only the first 20 pixels are inside.
        assert_eq!(
            pixel_region([90.0, 0.0, 50.0, 10.0], 2.0, [0, 0, 200, 100]),
            Some([179, 0, 21, 21])
        );
        assert_eq!(
            pixel_region([0.0, 0.0, 100.0, 100.0], 1.0, [40, 40, 10, 10]),
            Some([40, 40, 10, 10])
        );
    }

    #[test]
    fn bounds_outside_what_is_painted_have_no_region() {
        assert_eq!(
            pixel_region([200.0, 0.0, 5.0, 5.0], 1.0, [0, 0, 100, 100]),
            None
        );
    }

    /// A list of one quad per rect. `groups` are ranges of them, inner
    /// ones first.
    fn list(quads: &[[f32; 4]], groups: &[Range<usize>]) -> PaintList {
        let mut list = PaintList::default();
        let mut open = Vec::new();
        for i in 0..=quads.len() {
            for group in groups.iter().filter(|g| g.end == i) {
                let (from, mark) = open.pop().expect("groups nest");
                assert_eq!(from, group.start);
                list.close_mask(mark, 1.0);
            }
            let starting = groups.iter().rev().filter(|g| g.start == i);
            for group in starting {
                open.push((group.start, list.begin_group()));
            }
            if let Some(&rect) = quads.get(i) {
                let red = crate::paint::color::Color([1.0, 0.0, 0.0, 1.0]);
                let (clip, xf) = (crate::scene::Clip::NONE, crate::scene::IDENTITY);
                list.quads
                    .push(crate::scene::PaintQuad::fill(rect, red, clip, xf));
            }
        }
        list
    }

    /// Each pass as (level, whether it clears, the groups laid over in it).
    fn outline(plan: &Plan) -> Vec<(usize, bool, Vec<usize>)> {
        let laid = |pass: &Pass| {
            let groups = pass.draws.iter().filter_map(|draw| match draw {
                Draw::Group(g) => Some(*g),
                _ => None,
            });
            groups.collect()
        };
        let passes = plan.passes.iter();
        passes.map(|p| (p.level, p.clear, laid(p))).collect()
    }

    #[test]
    fn a_frame_without_groups_is_one_pass() {
        let paint = list(&[[0.0, 0.0, 10.0, 10.0]], &[]);
        let plan = Plan::new(&paint, 1.0, [100, 100], 8192);
        assert_eq!(outline(&plan), vec![(0, true, vec![])]);
        assert!(plan.sheets.is_empty());
    }

    #[test]
    fn groups_that_fit_share_a_pass_and_do_not_touch() {
        let quads = [[0.0, 0.0, 40.0, 40.0], [20.0, 20.0, 40.0, 40.0]];
        let paint = list(&quads, &[0..1, 1..2]);
        let plan = Plan::new(&paint, 1.0, [100, 100], 8192);
        assert_eq!(
            outline(&plan),
            vec![(1, true, vec![]), (0, true, vec![0, 1])]
        );
        let place = |g: usize| {
            let node = &plan.nodes[g];
            let [_, _, w, h] = node.region.unwrap();
            [node.at[0], node.at[1], w, h].map(|v| v as f32)
        };
        let [_, _, w, h] = intersect_rect(place(0), place(1));
        assert!(w <= 0.0 || h <= 0.0, "they overlap by {w} x {h}");
    }

    #[test]
    fn a_full_sheet_is_laid_over_before_it_is_used_again() {
        // Each covers the surface, and the sheet has room for four.
        let quads = [[0.0, 0.0, 128.0, 128.0]; 6];
        let groups: Vec<_> = (0..6).map(|i| i..i + 1).collect();
        let plan = Plan::new(&list(&quads, &groups), 1.0, [128, 128], 8192);
        assert_eq!(plan.sheets, vec![[256, 256]]);
        assert_eq!(
            outline(&plan),
            vec![
                (1, true, vec![]),
                (0, true, vec![0, 1, 2, 3]),
                (1, true, vec![]),
                (0, false, vec![4, 5]),
            ]
        );
    }

    #[test]
    fn inner_groups_have_a_sheet_of_their_own() {
        let quads = [[0.0, 0.0, 60.0, 60.0], [10.0, 10.0, 20.0, 20.0]];
        let plan = Plan::new(&list(&quads, &[1..2, 0..2]), 1.0, [100, 100], 8192);
        assert_eq!(plan.sheets.len(), 2);
        assert_eq!(
            outline(&plan),
            vec![(2, true, vec![]), (1, true, vec![0]), (0, true, vec![1])]
        );
    }

    #[test]
    fn a_sheet_holds_the_largest_group_even_at_the_limit() {
        let quads = [[0.0, 0.0, 100.0, 100.0]; 3];
        let plan = Plan::new(&list(&quads, &[0..1, 1..2, 2..3]), 1.0, [100, 100], 100);
        assert_eq!(plan.sheets, vec![[100, 100]]);
        let laid: Vec<usize> = outline(&plan).into_iter().flat_map(|p| p.2).collect();
        assert_eq!(laid, vec![0, 1, 2]);
    }
}
