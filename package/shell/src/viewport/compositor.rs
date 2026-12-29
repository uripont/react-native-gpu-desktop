//! GPU viewports composed by the host image pipeline: viewports that
//! name a scene render through the registered scene provider, which
//! publishes each viewport's result as a texture the image pipeline draws
//! like any other image. A viewport no provider claims draws nothing.

use super::scene_provider::{GpuContext, SceneProvider, SceneTextures, SceneView};
use crate::{paint::images::ImagePipeline, scene::PaintGpuViewport};

#[derive(Default)]
pub struct GpuViewports {
    scenes: Option<Box<dyn SceneProvider>>,
}
impl GpuViewports {
    /// Creates the registered scene provider (if any) on this device.
    pub fn install_scene_device(
        &mut self,
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter: wgpu::Adapter,
        instance: wgpu::Instance,
    ) {
        self.scenes = crate::viewport::scene_provider::create().map(|mut provider| {
            provider.install(GpuContext {
                device,
                queue,
                adapter,
                instance,
            });
            provider
        });
    }
    pub fn take_scene_events(&mut self) -> Vec<serde_json::Value> {
        self.scenes
            .as_mut()
            .map(|p| p.take_events())
            .unwrap_or_default()
    }
    pub fn diagnostic_command(&mut self, value: &serde_json::Value) {
        if let Some(provider) = &mut self.scenes {
            provider.diagnostic_command(value);
        }
    }
    pub fn diagnostic_scenes(&self) -> Vec<serde_json::Value> {
        self.scenes
            .as_ref()
            .map(|p| p.diagnostics())
            .unwrap_or_default()
    }

    /// Renders the viewports that name a scene through the provider and
    /// returns whether it drew anything. Without a provider, or for a
    /// viewport with no `scene`, nothing is drawn and no texture is composed.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        images: &mut ImagePipeline,
        views: &[PaintGpuViewport],
        scale: f32,
    ) -> bool {
        let Some(provider) = &mut self.scenes else {
            return false;
        };
        let scenes: Vec<SceneView> = views
            .iter()
            .filter(|v| !v.scene.is_empty())
            .map(|v| SceneView {
                tag: v.tag,
                rect: v.rect,
                scene: &v.scene,
                command: &v.command,
            })
            .collect();
        provider.render(device, &mut SceneTextures { images }, &scenes, scale)
    }
}
