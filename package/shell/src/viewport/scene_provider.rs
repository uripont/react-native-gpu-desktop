//! Scene providers: application-supplied GPU renderers behind
//! `RNGPUGPUViewport` components whose `scene` prop is set.
//!
//! The host owns the device, layout and composition; a provider owns what
//! the scene is. An embedding application links this crate into its own
//! binary, calls [`register`] and then [`crate::run`]:
//!
//! ```ignore
//! fn main() {
//!     rngpu_shell::scene_provider::register(rngpu_shell::scene_provider::Registration {
//!         device_requirements: |_adapter| Default::default(),
//!         create: || Box::new(MyScenes::default()),
//!         headless: None,
//!     });
//!     rngpu_shell::run();
//! }
//! ```
//!
//! Protocol with the application's JavaScript: the component's `command`
//! prop carries JSON to the provider (it reaches [`SceneView::command`]
//! whenever the prop changes); events the provider returns from
//! [`SceneProvider::take_events`] are emitted as the device event
//! `RNGPUSceneMessage`. While a scene viewport is focused or under the
//! cursor, the window runner forwards every key press and release
//! (`{tag, type: "key", key, pressed}`, with `key` the lowercased
//! character or key name, e.g. `"w"`, `"arrowup"`, `"space"`), wheel
//! (`type: "wheel"`) and blur (`type: "blur"`) as `RNGPUSceneInput`.
//! Tab and Escape are forwarded too but keep their host focus meaning.
//!
//! Without a registered provider, scene viewports draw nothing and no
//! input is forwarded.
use crate::paint::images::ImagePipeline;
use serde_json::Value;
use std::sync::{Mutex, OnceLock, PoisonError};

/// The wgpu the shell renders with, for providers that share its device.
pub use wgpu;

/// What a provider needs from the device the host opens.
#[derive(Default, Clone)]
pub struct DeviceRequirements {
    pub features: wgpu::Features,
    pub limits: wgpu::Limits,
}

/// The host's GPU objects, shared with the provider: the textures it
/// publishes must belong to this device.
#[derive(Clone)]
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter: wgpu::Adapter,
    pub instance: wgpu::Instance,
}

/// One laid-out scene viewport for the current frame.
pub struct SceneView<'a> {
    /// The component's Fabric tag; stable while it stays mounted.
    pub tag: i32,
    /// Layout rectangle in logical pixels: x, y, width, height.
    pub rect: [f32; 4],
    pub scene: &'a str,
    /// The latest `command` prop, verbatim (empty when unset): the generic
    /// channel for per-viewport props, JSON by convention.
    pub command: &'a str,
}

/// Publishes the texture the compositor samples at a scene viewport.
pub struct SceneTextures<'a> {
    pub(crate) images: &'a mut ImagePipeline,
}
impl SceneTextures<'_> {
    /// Compose `texture` (same device, sampled as sRGB) at viewport `tag`.
    /// Call again after the texture is replaced.
    pub fn put(&mut self, device: &wgpu::Device, tag: i32, texture: &wgpu::Texture) {
        self.images.put_texture(device, &texture_key(tag), texture);
    }
    /// Stop composing anything at viewport `tag`.
    pub fn remove(&mut self, tag: i32) {
        self.images.remove_dynamic_texture(&texture_key(tag));
    }
}
/// Image-store key prefix for viewport textures (`texture_key`).
pub(crate) const TEXTURE_KEY_PREFIX: &str = "rngpu-viewport://";

pub(crate) fn texture_key(tag: i32) -> String {
    format!("{TEXTURE_KEY_PREFIX}{tag}")
}

pub trait SceneProvider {
    /// Receives the host's device before the first [`SceneProvider::render`].
    fn install(&mut self, gpu: GpuContext);
    /// Called once per painted frame with every scene viewport that is
    /// mounted (zero-sized ones included, so unmounts can be noticed).
    /// Returns whether anything was drawn. The host keeps painting frames
    /// while any scene viewport has a non-zero size, whatever this returns.
    fn render(
        &mut self,
        device: &wgpu::Device,
        textures: &mut SceneTextures,
        views: &[SceneView],
        scale: f32,
    ) -> bool;
    /// `{"tag": i32, "message": Value}` items for `RNGPUSceneMessage`.
    fn take_events(&mut self) -> Vec<Value>;
    /// Observation for headless acceptance runs; one entry per surface.
    /// Headless capture waits until every entry has `"ready": true`.
    fn diagnostics(&self) -> Vec<Value> {
        Vec::new()
    }
    /// A command sent by a headless acceptance run to every surface.
    fn diagnostic_command(&mut self, _command: &Value) {}
}

/// When a [`Registration::headless`] hook runs during `--screenshot`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeadlessStage {
    /// After the first frame, once every provider surface reports ready.
    Ready,
    /// Just before the final screenshot is written.
    BeforeCapture,
}

pub struct Registration {
    pub device_requirements: fn(&wgpu::Adapter) -> DeviceRequirements,
    /// Called once per painter (each window or headless run).
    pub create: fn() -> Box<dyn SceneProvider>,
    /// Application acceptance or review runs under `--screenshot`.
    pub headless: Option<fn(HeadlessStage, &mut Headless)>,
}

static REGISTRATION: OnceLock<Registration> = OnceLock::new();

/// Orders GPU submissions on the shared device with the window's surface
/// reconfiguration. wgpu's `Surface::configure` waits for the device to go
/// idle and fails ("Failed to wait for GPU to come idle") when another
/// thread submits during that wait. The window runner holds this lock
/// around every configure; a provider that submits from its own threads
/// holds it around those submissions (the host's own paint and submits
/// run on the window thread and need not take it).
pub fn gpu_submit_lock() -> &'static Mutex<()> {
    static LOCK: Mutex<()> = Mutex::new(());
    &LOCK
}

/// `surface.configure` under [`gpu_submit_lock`].
pub(crate) fn configure_surface(
    surface: &wgpu::Surface,
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) {
    let _submits = gpu_submit_lock()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    surface.configure(device, config);
    crate::platform::tag_surface(surface);
}

/// Drawables the window may queue ahead of the display
/// (`desired_maximum_frame_latency`). With a scene provider registered the
/// default is 2: it lets the window thread acquire the next drawable while
/// its last composite still waits behind the provider's GPU work on the
/// shared queue, where 1 would make that acquire wait a whole extra refresh.
/// Without a provider (the stock shell) it starts at 1 (see
/// `frame_latency_adapts`). `RNGPU_FRAME_LATENCY` overrides either default.
/// Backends clamp it to what they support (Metal: 1..=2).
pub(crate) fn surface_frame_latency() -> u32 {
    std::env::var("RNGPU_FRAME_LATENCY")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|latency| *latency >= 1)
        .unwrap_or(if registered() { 2 } else { 1 })
}

/// Whether the window goes from one drawable to two when the display has to
/// wait for its frames (`app::window_state::Pace`).
pub(crate) fn frame_latency_adapts() -> bool {
    !registered() && std::env::var_os("RNGPU_FRAME_LATENCY").is_none()
}

/// Install the application's scene provider. Call once, before [`crate::run`].
pub fn register(registration: Registration) {
    if REGISTRATION.set(registration).is_err() {
        panic!("a scene provider is already registered");
    }
}
pub(crate) fn registered() -> bool {
    REGISTRATION.get().is_some()
}
pub(crate) fn device_requirements(adapter: &wgpu::Adapter) -> Option<DeviceRequirements> {
    REGISTRATION.get().map(|r| (r.device_requirements)(adapter))
}
pub(crate) fn create() -> Option<Box<dyn SceneProvider>> {
    REGISTRATION.get().map(|r| (r.create)())
}
pub(crate) fn run_headless(stage: HeadlessStage, headless: &mut Headless) {
    if let Some(hook) = REGISTRATION.get().and_then(|r| r.headless) {
        hook(stage, headless);
    }
}

pub use crate::testing::Headless;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_keys_use_the_prefix_the_image_store_dispatches_on() {
        // paint/images treats keys with this prefix as composed GPU viewport
        // textures (never loaded from a URI); the two must stay in step.
        assert_eq!(texture_key(7), "rngpu-viewport://7");
        assert!(texture_key(-1).starts_with("rngpu-viewport://"));
    }
}
