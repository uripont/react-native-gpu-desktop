//! GPU viewports: `RNGPUGPUViewport` components that show wgpu content
//! inside the React tree. The host owns the device and composes each
//! viewport's texture like an image; what a viewport draws comes from the
//! registered scene provider (`scene_provider`, the embedding seam). With
//! no provider, a viewport draws nothing.
//!
//! Submodules: `scene_provider` (public API for embedders) and
//! `compositor` (calls the provider and composes its textures).

pub(crate) mod compositor;
pub mod scene_provider;
