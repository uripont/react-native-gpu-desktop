//! The windowed runner's per-window state: the wgpu surface, the retained
//! frame loop's bookkeeping, scene-viewport key forwarding, webview
//! upkeep and one `draw` (host animations, paint, present).

use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::{
    dpi::{LogicalPosition, LogicalSize},
    event::ElementState,
    window::Window,
};

use crate::a11y;
use crate::input;
use crate::testing::window_probe;
use crate::viewport::scene_provider::configure_surface;

use super::{paint_frame, Shared};

/// Notices a display that has to wait for the app's frames. The surface
/// starts with one frame in flight, for the least delay from input to
/// display. The CPU and the GPU then take turns, so once the two together
/// need more than a refresh, frames are dropped even if each alone would
/// keep up. From then on the surface has two in flight.
#[derive(Default)]
pub(super) struct Pace {
    behind: u8,
}

impl Pace {
    /// How far behind means it: a stray slow frame does not.
    const LIMIT: u8 = 16;

    /// Notes how long the next frame of the surface took to come. A display
    /// that keeps up hands it out within a refresh. True once it is time
    /// for a second frame in flight.
    fn note(&mut self, waited: Duration, refresh: Duration) -> bool {
        self.behind = if waited > refresh {
            (self.behind + 2).min(Self::LIMIT)
        } else {
            self.behind.saturating_sub(1)
        };
        self.behind == Self::LIMIT
    }
}

pub(crate) struct WindowState {
    pub(crate) shared: Shared,
    pub(super) surface: wgpu::Surface<'static>,
    pub(super) surface_config: wgpu::SurfaceConfiguration,
    /// None when the number of frames in flight is not to change.
    pub(super) pace: Option<Pace>,
    pub(crate) hits: Vec<crate::scene::HitRect>,
    pub(super) cursor: (f32, f32),
    pub(crate) occluded: bool,
    pub(crate) draw_count: u64,
    pub(super) first_frame_presented: bool,
    pub(crate) surface_timeouts: u64,
    pub(crate) surface_occlusions: u64,
    pub(super) surface_retry_at: Option<Instant>,
    pub(super) instance: wgpu::Instance,
    pub(crate) window: Arc<Window>,
    /// Webview manager (None when no provider is compiled/selected;
    /// webview nodes then just paint their background).
    pub(super) webviews: Option<crate::webview::WebViews>,
    /// Current modifier state (winit reports it separately from keys).
    pub(super) modifiers: winit::keyboard::ModifiersState,
    /// The main button, while it is down on a node.
    pub(super) press: Option<input::Press>,
    /// The text a drag that began in it is selecting in.
    pub(super) selecting: Option<input::TextDrag>,
    /// Quick presses in a row, for double and triple clicks.
    pub(super) clicks: input::ClickCount,
    /// Cursor icon currently set on the window (avoid resetting it
    /// every motion event).
    pub(super) cursor_icon: u8,
    /// The field the input method composes for and where it was told the
    /// caret is, in logical pixels; None while it is off, as it is unless a
    /// text field has the focus.
    pub(super) ime_target: Option<(i32, [f32; 4])>,
    /// Platform accessibility adapter. Inert (no tree is built) until
    /// an assistive technology attaches.
    pub(super) a11y: crate::platform::Accessibility,
}

impl WindowState {
    // Scene viewport input (see scene_provider), only with a provider.
    pub(super) fn scene_tag_at_cursor(&self) -> Option<i32> {
        if !crate::viewport::scene_provider::registered() {
            return None;
        }
        let tag = self.hit_at(self.cursor.0, self.cursor.1)?.id as i32;
        let state = self.shared.fabric.state.borrow();
        state
            .nodes
            .get(&tag)?
            .gpu
            .as_ref()
            .filter(|gpu| !gpu.scene.is_empty())
            .map(|_| tag)
    }
    /// Forward a key press or release to the scene viewport under the
    /// pointer (or the focused one) as `RNGPUSceneInput`. Returns true
    /// when the key was consumed; Tab and Escape stay with the host's
    /// focus traversal so the viewport is never a keyboard trap.
    pub(super) fn scene_key(&mut self, event: &winit::event::KeyEvent) -> bool {
        use winit::keyboard::{Key, NamedKey};
        if !crate::viewport::scene_provider::registered() {
            return false;
        }
        let key = match &event.logical_key {
            Key::Character(text) => text.to_lowercase(),
            Key::Named(named) => format!("{named:?}").to_lowercase(),
            _ => return false,
        };
        let tag = {
            let state = self.shared.fabric.state.borrow();
            let focused = state.focused();
            // Typing into a focused TextInput is never hijacked.
            if focused.is_some_and(|tag| state.input_text(tag).is_some()) {
                return false;
            }
            let focused_scene = focused.filter(|tag| {
                state
                    .nodes
                    .get(tag)
                    .and_then(|node| node.gpu.as_ref())
                    .is_some_and(|gpu| !gpu.scene.is_empty())
            });
            drop(state);
            match self.scene_tag_at_cursor().or(focused_scene) {
                Some(tag) => tag,
                None => return false,
            }
        };
        self.shared.rt.emit(
            "RNGPUSceneInput",
            &serde_json::json!({
                "tag": tag,
                "type": "key",
                "key": key,
                "pressed": event.state == ElementState::Pressed,
            }),
        );
        !matches!(
            event.logical_key,
            Key::Named(NamedKey::Tab | NamedKey::Escape)
        )
    }

    /// Webview upkeep outside the paint: drain JS commands into the
    /// provider, reconcile instances with the flattened webview list,
    /// and feed provider events back through the Fabric emitters.
    /// Returns true when another frame should be scheduled.
    pub(super) fn pump_webviews(&mut self) -> bool {
        let Some(webviews) = &mut self.webviews else {
            return false;
        };
        {
            let mut state = self.shared.fabric.state.borrow_mut();
            window_probe::log_initial_layout(state.flat.is_none(), self.occluded);
            state.ensure_provider_layout();
            self.hits = state
                .flat
                .as_ref()
                .map(|flat| flat.paint.hits.clone())
                .unwrap_or_default();
        }
        let commands = std::mem::take(&mut self.shared.fabric.state.borrow_mut().webview_commands);
        webviews.run_commands(commands);

        let views: Vec<crate::scene::PaintWebView> = {
            let state = self.shared.fabric.state.borrow();
            state
                .flat
                .as_ref()
                .map(|f| {
                    f.paint
                        .webviews
                        .iter()
                        .map(|w| crate::scene::PaintWebView {
                            tag: w.tag,
                            src: w.src.clone(),
                            rect: w.rect,
                            opacity: w.opacity,
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        webviews.sync(
            &views,
            &crate::webview::SyncCtx {
                window: &self.window,
            },
        );
        if webviews.dispatch_events(&self.shared.fabric) {
            self.shared.rt.finish_turn();
        }
        webviews.needs_pump()
    }

    pub(super) fn draw(&mut self) {
        if self.surface_retry_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        self.draw_count += 1;
        if self.occluded {
            return;
        }
        let t_frame = Instant::now();
        // Host animations step on the display frame, before JS's rAF
        // callbacks, so both see the same frame.
        super::host_frame(&self.shared.fabric, &self.shared.rt);
        self.shared.rt.frame();
        let t_acquire = Instant::now();
        let mut acquired = self.surface.get_current_texture();
        if let wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Suboptimal(_) =
            acquired
        {
            // A suboptimal one comes with a texture, and the surface cannot be
            // configured while that is held. JS has had its frame, so this one
            // is drawn rather than left to the next.
            drop(acquired);
            configure_surface(&self.surface, &self.shared.device, &self.surface_config);
            acquired = self.surface.get_current_texture();
        }
        let frame = match acquired {
            wgpu::CurrentSurfaceTexture::Success(frame) => {
                self.surface_retry_at = None;
                frame
            }
            wgpu::CurrentSurfaceTexture::Timeout => {
                self.surface_timeouts += 1;
                self.surface_retry_at = Some(Instant::now() + Duration::from_millis(100));
                return;
            }
            wgpu::CurrentSurfaceTexture::Occluded => {
                // Metal can report native occlusion before winit sends its event.
                // Keep timers and WebViews alive without spinning on nextDrawable.
                self.surface_occlusions += 1;
                self.surface_retry_at = Some(Instant::now() + Duration::from_millis(250));
                return;
            }
            stale @ (wgpu::CurrentSurfaceTexture::Outdated
            | wgpu::CurrentSurfaceTexture::Suboptimal(_)) => {
                // Still changing size: the next frame tries again.
                drop(stale);
                self.window.request_redraw();
                return;
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                // The surface was lost: rebuild it. If that fails, back off
                // and retry on a later frame instead of giving up on the
                // window.
                match self.instance.create_surface(self.window.clone()) {
                    Ok(surface) => {
                        self.surface = surface;
                        configure_surface(&self.surface, &self.shared.device, &self.surface_config);
                        self.window.request_redraw();
                    }
                    Err(e) => {
                        log::warn!("window surface lost; recreation failed, retrying: {e}");
                        self.surface_retry_at = Some(Instant::now() + Duration::from_millis(250));
                    }
                }
                return;
            }
            wgpu::CurrentSurfaceTexture::Validation => super::fatal(
                "acquiring the window surface texture: wgpu reported a validation error",
            ),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let scale = self.window.scale_factor() as f32;
        let t_paint = Instant::now();
        // A commit, focus change, or scroll since the last frame: the
        // accessibility tree may be stale too.
        let changed = self.shared.fabric.state.borrow().dirty;
        self.hits = paint_frame(
            &mut self.shared,
            &view,
            self.surface_config.width,
            self.surface_config.height,
            scale,
        );
        let t_present = Instant::now();
        self.shared.queue.present(frame);
        // `keep_pace` can configure the surface again, which Direct3D 12
        // refuses while anything still refers to one of its textures.
        drop(view);
        self.keep_pace(t_paint - t_acquire);
        if !self.first_frame_presented {
            self.first_frame_presented = true;
            // bench/measure.py waits for this exact stderr line, so it stays
            // a raw print rather than a log record.
            eprintln!("first-frame-ready");
        }
        if changed {
            self.update_a11y();
            self.update_ime();
        }
        // Asked for with RNGPU_PROFILE, so printed whatever RUST_LOG says;
        // dev/linux-vm.sh counts these lines.
        if std::env::var_os("RNGPU_PROFILE").is_some() {
            eprintln!(
                "frame: js+commit {:?} acquire {:?} paint {:?} present {:?}",
                t_acquire - t_frame,
                t_paint - t_acquire,
                t_present - t_paint,
                t_present.elapsed()
            );
        }
        if self.shared.rt.frame_requested() || super::wants_frames(&self.shared.fabric) {
            self.window.request_redraw();
        }
    }

    /// Allows a second frame in flight if the display keeps waiting, the
    /// last time for `waited`.
    fn keep_pace(&mut self, waited: Duration) {
        let Some(pace) = &mut self.pace else {
            return;
        };
        let monitor = self.window.current_monitor();
        let rate = monitor.and_then(|m| m.refresh_rate_millihertz());
        let refresh = Duration::from_secs_f64(1000.0 / f64::from(rate.unwrap_or(60_000).max(1000)));
        if pace.note(waited, refresh) {
            self.pace = None;
            self.surface_config.desired_maximum_frame_latency = 2;
            configure_surface(&self.surface, &self.shared.device, &self.surface_config);
        }
    }

    /// Lay out and paint for the window's size and density as they are.
    pub(super) fn fit_window(&mut self) {
        let size = self.window.inner_size();
        // A minimised window on Windows. The app keeps the layout it had.
        if size.width == 0 || size.height == 0 {
            return;
        }
        let scale = self.window.scale_factor();
        self.surface_config.width = size.width;
        self.surface_config.height = size.height;
        configure_surface(&self.surface, &self.shared.device, &self.surface_config);
        let (width, height) = (size.width as f64 / scale, size.height as f64 / scale);
        self.shared.fabric.constrain(width, height, scale);
        let rt = &self.shared.rt;
        rt.modules().system.dims.set((width, height, scale));
        rt.emit("didUpdateDimensions", &rt.modules().system.dimensions());
        self.window.request_redraw();
    }

    /// Turns the platform's input method on while a text field has the
    /// focus, and keeps its candidate window next to the caret.
    fn update_ime(&mut self) {
        let target = self.shared.fabric.state.borrow().composition_target();
        if target == self.ime_target {
            return;
        }
        // What was being composed for another field stays behind.
        if self.ime_target.map(|(tag, _)| tag) != target.map(|(tag, _)| tag) {
            self.stop_ime();
        }
        let Some((_, [x, y, w, h])) = target else {
            return;
        };
        if self.ime_target.is_none() {
            crate::platform::start_text_input(&self.window);
            self.window.set_ime_allowed(true);
        }
        self.window.set_ime_cursor_area(
            LogicalPosition::new(x, y),
            LogicalSize::new(w.max(1.0), h.max(1.0)),
        );
        self.ime_target = target;
    }

    /// Turns the input method off, dropping what it holds.
    pub(super) fn stop_ime(&mut self) {
        if self.ime_target.take().is_some() {
            self.window.set_ime_allowed(false);
            crate::platform::discard_composition();
        }
    }

    pub(super) fn is_composing(&self) -> bool {
        let fabric = self.shared.fabric.state.borrow();
        fabric.focused().is_some_and(|tag| fabric.is_composing(tag))
    }

    /// Push the current tree to the platform adapter (a no-op while no
    /// assistive technology is attached).
    pub(super) fn update_a11y(&mut self) {
        let state = self.shared.fabric.state.borrow();
        let title = self.window.title();
        let scale = self.window.scale_factor();
        self.a11y
            .update_if_active(|| a11y::tree(&state, &title, scale));
    }

    pub(super) fn hit_at(&self, x: f32, y: f32) -> Option<&crate::scene::HitRect> {
        input::hit_at(&self.hits, x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paced(waits_ms: impl IntoIterator<Item = u64>) -> bool {
        let mut pace = Pace::default();
        let refresh = Duration::from_millis(16);
        waits_ms
            .into_iter()
            .any(|ms| pace.note(Duration::from_millis(ms), refresh))
    }

    #[test]
    fn a_display_that_keeps_up_gets_one_frame_at_a_time() {
        assert!(!paced([10; 1000]));
        // Now and then something else holds a frame up.
        assert!(!paced((0..1000).map(|i| if i % 20 == 0 {
            100
        } else {
            10
        })));
    }

    #[test]
    fn a_display_that_waits_gets_a_second_frame() {
        assert!(paced([20; 8]));
        assert!(!paced([20; 7]));
        // Two refreshes for one frame, one for the next.
        assert!(paced((0..100).map(|i| if i % 2 == 0 { 30 } else { 10 })));
    }
}
