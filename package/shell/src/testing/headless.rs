//! Bounded headless driver for an application's own acceptance or review
//! runs under `--screenshot` (scene_provider::Registration::headless).
//! It drives the real runtime, Fabric hit regions and painter; it never
//! synthesizes OS input.
use crate::app::{host_frame, paint_frame, Shared};
use serde_json::Value;
use std::time::Duration;

pub struct Headless<'a> {
    pub(crate) shared: &'a mut Shared,
    pub(crate) view: &'a wgpu::TextureView,
    pub(crate) texture: &'a wgpu::Texture,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) scale: f32,
    pub(crate) out_path: &'a str,
}
impl Headless<'_> {
    /// One frame: pump the JS runtime, run its frame callbacks, paint.
    pub fn frame(&mut self) {
        self.shared.rt.pump();
        self.shared.rt.frame();
        paint_frame(self.shared, self.view, self.width, self.height, self.scale);
    }
    /// The host's animation frame first, as the window runner does, then
    /// [`Headless::frame`].
    pub fn host_frame(&mut self) {
        host_frame(&self.shared.fabric, &self.shared.rt);
        self.frame();
    }
    /// Wait for all submitted GPU work (bounded to 30 seconds).
    pub fn flush(&self) {
        self.shared
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .expect("GPU work of a headless run completes within 30s");
    }
    /// Press and release the topmost hit region over the centre of the text
    /// node whose content is `label`, through Fabric's touch dispatch.
    /// Panics (a failed acceptance check) when no such text is on screen.
    pub fn click(&mut self, label: &str) {
        self.frame();
        super::click::click_label(&self.shared.fabric, &self.shared.rt, label)
            .unwrap_or_else(|e| panic!("headless click: {e}"));
    }
    /// Read back the last painted frame as a PNG. A failure is logged.
    pub fn capture_png(&self, filename: &str) {
        if let Err(e) = crate::paint::capture::save_png(
            &self.shared.device,
            &self.shared.queue,
            self.texture,
            self.width,
            self.height,
            filename,
        ) {
            log::error!("{e}");
        }
    }
    /// Layout rectangles (logical pixels) of every mounted GPU viewport.
    pub fn gpu_viewport_rects(&self) -> Vec<[f32; 4]> {
        let state = self.shared.fabric.state.borrow();
        state
            .flat
            .as_ref()
            .map(|flat| flat.paint.gpu_viewports.iter().map(|v| v.rect).collect())
            .unwrap_or_default()
    }
    /// Contents of every mounted text node.
    pub fn texts(&self) -> Vec<String> {
        let state = self.shared.fabric.state.borrow();
        state
            .nodes
            .values()
            .filter_map(|n| n.text.as_ref().map(|t| t.content().to_owned()))
            .collect()
    }
    /// URIs of every mounted image node.
    pub fn image_uris(&self) -> Vec<String> {
        let state = self.shared.fabric.state.borrow();
        state
            .nodes
            .values()
            .filter_map(|n| n.img.as_ref().map(|i| i.source.uri.clone()))
            .collect()
    }
    /// Mounted webviews in the last painted frame.
    pub fn webview_count(&self) -> usize {
        let state = self.shared.fabric.state.borrow();
        state
            .flat
            .as_ref()
            .map_or(0, |flat| flat.paint.webviews.len())
    }
    pub fn scene_diagnostics(&self) -> Vec<Value> {
        self.shared.painter.diagnostic_scenes()
    }
    pub fn scene_command(&mut self, command: &Value) {
        self.shared.painter.diagnostic_command(command);
    }
    /// Physical size of the render target.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    pub fn scale(&self) -> f32 {
        self.scale
    }
    /// The `--screenshot` path; acceptance artifacts are written beside it.
    pub fn out_path(&self) -> &str {
        self.out_path
    }
    pub fn device(&self) -> &wgpu::Device {
        &self.shared.device
    }
    pub fn queue(&self) -> &wgpu::Queue {
        &self.shared.queue
    }
}
