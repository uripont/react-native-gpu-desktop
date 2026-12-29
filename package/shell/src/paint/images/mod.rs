//! Image rendering: the registry of decoded textures keyed by URI. Loading
//! happens lazily on the first paint that references a URI: a local source
//! within that frame, a remote one on another thread, which asks for a new
//! frame when it is done. A source that fails does not paint (RN semantics:
//! a broken source renders the empty view, whose background/border still
//! draw) and is tried again once it has been off screen.
//!
//! Submodules: `resolve` (URI to bytes), `remote` (downloads), `decode`
//! (bytes to RGBA), `animation` (GIF frames and their timing), `svg` (SVG,
//! drawn by resvg), `load` (any of those, ready to upload), `mips` (the
//! smaller copies), `events` (what the views are told) and `pipeline`
//! (resize-mode geometry and the wgpu draw).

mod animation;
mod decode;
mod events;
mod load;
mod mips;
mod pipeline;
mod remote;
mod resolve;
#[cfg(feature = "svg")]
mod svg;
#[cfg(not(feature = "svg"))]
#[path = "svg_off.rs"]
mod svg;

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

use animation::Playback;
use cosmic_text::fontdb::Database;
use load::{draw_svg, load, off_size, svg_pixels, Loaded, Still};

pub(crate) use decode::{header_size, size_of};
pub use events::ImageEvent;
pub(crate) use load::thumbnail;
pub use pipeline::ImagePipeline;
pub(crate) use remote::{fetch, is_cached, is_remote};
pub(crate) use resolve::load_bytes;
use svg::Svg;

use wgpu::util::DeviceExt;

use crate::native::Host;
use crate::scene::ImageSource;

/// What a background load hands the paint thread.
type Arrival = (Arc<ImageSource>, Result<Loaded, String>);

/// Hand a loaded source to the paint thread and ask it for a frame. Quiet
/// when the window is gone.
fn deliver(arrive: &Sender<Arrival>, host: Option<&Host>, arrival: Arrival) {
    if arrive.send(arrival).is_ok() {
        if let Some(host) = host {
            host.repaint();
        }
    }
}

// ---------- Texture store ----------

enum Entry {
    Ready {
        /// The texture object (dynamic entries are compared by identity).
        texture: wgpu::Texture,
        /// Bind groups with the clamping and repeating samplers; repeat
        /// is only sampled by resizeMode "repeat".
        clamp: wgpu::BindGroup,
        repeat: wgpu::BindGroup,
        /// The size it is drawn at, in CSS px. That is the texture's size,
        /// except for an SVG, whose texture is as sharp as it is drawn.
        natural: (f32, f32),
        /// The SVG behind the texture, to draw again at another size.
        vector: Option<Arc<Svg>>,
        /// The last frame that drew it; None for textures owned elsewhere
        /// (GPU viewports), which their owner removes.
        last_used: Option<u64>,
    },
    /// On its way from another thread, which sends to `arrivals`.
    Loading,
    Failed {
        message: String,
        last_used: u64,
    },
}

/// Where the image at a URI stands.
enum Status<'a> {
    Ready(f32, f32),
    Loading,
    Failed(&'a str),
}

/// Decoded images kept in GPU memory. Past this, the ones that have gone
/// undrawn the longest are dropped and load again if they come back.
const IMAGE_BUDGET_BYTES: u64 = 256 * 1024 * 1024;

pub struct ImageStore {
    entries: HashMap<Arc<ImageSource>, Entry>,
    /// Animated images by source. Their entries hold the frame on screen.
    animations: HashMap<Arc<ImageSource>, Playback>,
    /// Off in headless screenshots, which show each animation's first frame.
    animate: bool,
    arrivals: Receiver<Arrival>,
    /// Cloned into each background load.
    arrive: Sender<Arrival>,
    /// Asks for a frame when an image arrives.
    host: Option<Host>,
    /// Counts prepared frames, for `Entry::Ready::last_used`.
    frame: u64,
    /// Device pixels per CSS px on the display of the current frame.
    scale: f32,
    /// The fonts SVG text is shaped with.
    fonts: Arc<Database>,
    /// SVGs being drawn again at another size, one redraw at a time each.
    redrawing: HashSet<Arc<ImageSource>>,
    layout: wgpu::BindGroupLayout,
    clamp_sampler: wgpu::Sampler,
    repeat_sampler: wgpu::Sampler,
}

impl ImageStore {
    fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("image bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = |mode: wgpu::AddressMode, label: &str| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        let (arrive, arrivals) = channel();
        Self {
            entries: HashMap::new(),
            animations: HashMap::new(),
            animate: true,
            arrivals,
            arrive,
            host: None,
            frame: 0,
            scale: 1.0,
            fonts: Arc::new(Database::new()),
            redrawing: HashSet::new(),
            layout,
            clamp_sampler: sampler(wgpu::AddressMode::ClampToEdge, "image clamp"),
            repeat_sampler: sampler(wgpu::AddressMode::Repeat, "image repeat"),
        }
    }

    /// Upload pixels, with their mip levels, as a texture.
    fn upload(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rgba: &[u8],
        (width, height): (u32, u32),
        natural: (f32, f32),
        vector: Option<Arc<Svg>>,
    ) -> Entry {
        let texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("image"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: mips::level_count(width, height),
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            rgba,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.entry(device, texture, &view, Some(self.frame), natural, vector)
    }

    /// Upload one frame of an animation.
    fn upload_frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        playback: &Playback,
        index: usize,
    ) -> Entry {
        let size = playback.size();
        let natural = (size.0 as f32, size.1 as f32);
        self.upload(device, queue, &playback.pixels(index), size, natural, None)
    }

    /// The bind groups sampling `view` of `texture`.
    fn entry(
        &self,
        device: &wgpu::Device,
        texture: wgpu::Texture,
        view: &wgpu::TextureView,
        last_used: Option<u64>,
        natural: (f32, f32),
        vector: Option<Arc<Svg>>,
    ) -> Entry {
        let bind = |sampler: &wgpu::Sampler| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("image bg"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            })
        };
        Entry::Ready {
            clamp: bind(&self.clamp_sampler),
            repeat: bind(&self.repeat_sampler),
            texture,
            natural,
            vector,
            last_used,
        }
    }

    /// Register an externally owned GPU texture (GPU viewports).
    /// Contents update in place via the owner's blits; the
    /// entry is a sampled view + bind groups around the object.
    fn put_texture(&mut self, device: &wgpu::Device, key: &str, texture: &wgpu::Texture) {
        // External textures retain their identity while their contents
        // change. Keep the view and bindings until resize/replacement instead
        // of allocating three GPU objects for every composed frame.
        let source = ImageSource::plain(key);
        if let Some(Entry::Ready {
            texture: previous, ..
        }) = self.entries.get(&source)
        {
            if previous == texture {
                return;
            }
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let size = (texture.width() as f32, texture.height() as f32);
        let entry = self.entry(device, texture.clone(), &view, None, size, None);
        self.entries.insert(Arc::new(source), entry);
    }

    /// Upload what background loads finished and move the animations on
    /// screen along. True when what is on screen is out of date.
    fn receive(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        let mut any = false;
        while let Ok((src, loaded)) = self.arrivals.try_recv() {
            self.redrawing.remove(&src);
            // A redraw that fails keeps the texture on screen; a load that
            // fails shows its failure.
            if loaded.is_err() && matches!(self.entries.get(&src), Some(Entry::Ready { .. })) {
                continue;
            }
            let entry = self.finish(device, queue, &src, loaded);
            self.entries.insert(src, entry);
            any = true;
        }
        // Animations move on whether or not an image arrived.
        let visible: Vec<Arc<ImageSource>> = self.visible_animations().cloned().collect();
        for src in &visible {
            any |= self.advance(device, queue, src);
        }
        any
    }

    fn is_svg(&self, src: &Arc<ImageSource>) -> bool {
        matches!(
            self.entries.get(src),
            Some(Entry::Ready {
                vector: Some(_),
                ..
            })
        )
    }

    /// Whether sampling the texture at `src` gives linear light: a GPU
    /// viewport's may be in an sRGB or float format. All others hold sRGB
    /// values that are used as they are.
    fn is_linear(&self, src: &Arc<ImageSource>) -> bool {
        use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
        matches!(
            self.entries.get(src),
            Some(Entry::Ready { texture, .. }) if !matches!(texture.format(), Bgra8Unorm | Rgba8Unorm)
        )
    }

    /// Whether a background load or redraw is still under way.
    fn loading(&self) -> bool {
        !self.redrawing.is_empty() || self.entries.values().any(|e| matches!(e, Entry::Loading))
    }

    fn finish(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        src: &Arc<ImageSource>,
        loaded: Result<Loaded, String>,
    ) -> Entry {
        match loaded {
            Ok(Loaded::Still(still)) => {
                let Still {
                    rgba,
                    size,
                    natural,
                    vector,
                } = still;
                self.upload(device, queue, &rgba, size, natural, vector)
            }
            Ok(Loaded::Animated(animation)) => {
                // The first frame shows from the moment the image arrives.
                let playback = Playback::new(animation, Instant::now());
                let entry = self.upload_frame(device, queue, &playback, 0);
                self.animations.insert(src.clone(), playback);
                entry
            }
            Err(message) => {
                // A data: URI can be megabytes long.
                let name: String = src.uri.chars().take(200).collect();
                log::warn!("cannot load image {name}: {message}");
                Entry::Failed {
                    message,
                    last_used: self.frame,
                }
            }
        }
    }

    /// The image at a URI, which starts loading on first sight. `None` for
    /// a GPU viewport that has not drawn yet.
    fn resolve(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        src: &Arc<ImageSource>,
    ) -> Option<Status<'_>> {
        if !self.entries.contains_key(src) {
            // Dynamic keys are only ever inserted via put_texture;
            // absent means no frame yet, not a load failure.
            if src
                .uri
                .starts_with(crate::viewport::scene_provider::TEXTURE_KEY_PREFIX)
            {
                return None;
            }
            let max_dim = device.limits().max_texture_dimension_2d;
            let scale = self.scale;
            let entry = if is_remote(&src.uri) {
                let (arrive, host, name, fonts) = (
                    self.arrive.clone(),
                    self.host.clone(),
                    src.clone(),
                    self.fonts.clone(),
                );
                fetch(src.clone(), move |bytes| {
                    let loaded = bytes.and_then(|bytes| load(&bytes, max_dim, scale, &fonts));
                    deliver(&arrive, host.as_ref(), (name, loaded));
                });
                Entry::Loading
            } else {
                let loaded = load_bytes(&src.uri)
                    .and_then(|bytes| load(&bytes, max_dim, scale, &self.fonts));
                self.finish(device, queue, src, loaded)
            };
            self.entries.insert(src.clone(), entry);
        }
        self.advance(device, queue, src);
        match self.entries.get_mut(src)? {
            Entry::Ready {
                natural, last_used, ..
            } => {
                if let Some(used) = last_used {
                    *used = self.frame;
                }
                Some(Status::Ready(natural.0, natural.1))
            }
            Entry::Loading => Some(Status::Loading),
            Entry::Failed { message, last_used } => {
                *last_used = self.frame;
                Some(Status::Failed(message))
            }
        }
    }

    /// Draw an SVG again when the size it is drawn at, `scale` device px per
    /// CSS px, has moved off its texture's. The old texture stays on screen
    /// until the new one arrives.
    fn redraw_svg(&mut self, device: &wgpu::Device, src: &Arc<ImageSource>, scale: f32) {
        let Some(Entry::Ready {
            texture,
            natural,
            vector: Some(svg),
            ..
        }) = self.entries.get(src)
        else {
            return;
        };
        if self.redrawing.contains(src) {
            return;
        }
        let max_dim = device.limits().max_texture_dimension_2d;
        let Some(want) = svg_pixels(*natural, scale, max_dim) else {
            return;
        };
        if !off_size((texture.width(), texture.height()), want) {
            return;
        }
        self.redrawing.insert(src.clone());
        let svg = svg.clone();
        let (arrive, host, name) = (self.arrive.clone(), self.host.clone(), src.clone());
        std::thread::spawn(move || {
            let loaded = draw_svg(svg, want);
            deliver(&arrive, host.as_ref(), (name, loaded));
        });
    }

    /// Bring the loaded images back under the budget, never dropping one
    /// that the current frame draws, and forget the failures it did not
    /// meet.
    fn trim(&mut self) {
        let frame = self.frame;
        self.entries.retain(
            |_, entry| !matches!(entry, Entry::Failed { last_used, .. } if *last_used != frame),
        );
        let loaded = self.entries.iter().filter_map(|(src, entry)| match entry {
            Entry::Ready {
                texture,
                last_used: Some(used),
                ..
            } => {
                // Four bytes a pixel, and a third more for the mip levels.
                let bytes = u64::from(texture.width()) * u64::from(texture.height()) * 16 / 3;
                Some((src, *used, bytes))
            }
            _ => None,
        });
        for src in over_budget(loaded, self.frame, IMAGE_BUDGET_BYTES) {
            self.entries.remove(&src);
        }
        self.animations
            .retain(|src, _| self.entries.contains_key(src));
    }

    /// Whether the last frame drew the entry at `src`.
    fn drawn_last(&self, src: &Arc<ImageSource>) -> bool {
        matches!(
            self.entries.get(src),
            Some(Entry::Ready { last_used: Some(used), .. }) if *used == self.frame
        )
    }

    /// The animations the last frame drew.
    fn visible_animations(&self) -> impl Iterator<Item = &Arc<ImageSource>> {
        self.animations.keys().filter(|src| self.drawn_last(src))
    }

    /// When the next frame of an animation on screen is due.
    fn next_frame_due(&self, now: Instant) -> Option<Instant> {
        if !self.animate {
            return None;
        }
        self.visible_animations()
            .filter_map(|src| self.animations.get(src)?.frame_at(now).1)
            .min()
    }

    /// Show the frame an animation is at now, if that is not the one on
    /// screen. True when the frame on screen changed.
    fn advance(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        src: &Arc<ImageSource>,
    ) -> bool {
        let Some(playback) = self.animations.get(src).filter(|_| self.animate) else {
            return false;
        };
        let (index, _) = playback.frame_at(Instant::now());
        if index == playback.shown {
            return false;
        }
        let entry = self.upload_frame(device, queue, playback, index);
        self.entries.insert(src.clone(), entry);
        if let Some(playback) = self.animations.get_mut(src) {
            playback.shown = index;
        }
        true
    }
}

/// Which of the (uri, last used frame, bytes) entries to drop, oldest
/// first, so that the rest fit in `budget`.
fn over_budget<'a>(
    loaded: impl Iterator<Item = (&'a Arc<ImageSource>, u64, u64)>,
    frame: u64,
    budget: u64,
) -> Vec<Arc<ImageSource>> {
    let mut loaded: Vec<_> = loaded.collect();
    let mut total: u64 = loaded.iter().map(|(_, _, bytes)| bytes).sum();
    loaded.sort_by_key(|(_, used, _)| *used);
    let mut drop = Vec::new();
    for (src, used, bytes) in loaded {
        if total <= budget || used == frame {
            break;
        }
        total -= bytes;
        drop.push(src.clone());
    }
    drop
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eviction_drops_the_longest_undrawn_images_and_never_a_visible_one() {
        let uris: Vec<Arc<ImageSource>> = ["a", "b", "c"]
            .map(|uri| Arc::new(ImageSource::plain(uri)))
            .to_vec();
        let drop = |last_used: [u64; 3], budget| {
            let loaded = uris.iter().zip(last_used).map(|(u, used)| (u, used, 10));
            over_budget(loaded, 9, budget)
        };
        assert!(drop([1, 2, 9], 30).is_empty());
        assert_eq!(drop([3, 2, 9], 20), [uris[1].clone()]);
        assert_eq!(drop([9, 9, 9], 0), []);
    }
}
