//! Windowed runner on winit: the event loop, Fifo-paced presentation to
//! the wgpu surface, mouse and keyboard events routed through `input`,
//! webview upkeep, and the AccessKit adapter (see `a11y`). winit supplies
//! the window and events; this file is the glue that drives a frame.

use std::sync::mpsc;
use std::time::Instant;

use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Theme, Window, WindowId},
};

use crate::a11y;
use crate::input;
use crate::paint::painter::Painter;
use crate::testing::window_probe::Probe;
use crate::viewport::scene_provider::{
    configure_surface, frame_latency_adapts, surface_frame_latency, GpuContext,
};

use super::window_state::WindowState;
use super::{boot, Shared, SIZE};

/// What wakes the event loop besides the window itself.
enum UserEvent {
    Accessibility(accesskit_winit::Event),
    /// A native module has something for JavaScript; `about_to_wait`
    /// delivers it.
    NativeModule,
    /// There is a link in `App::links`.
    Link,
}

impl From<accesskit_winit::Event> for UserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Accessibility(event)
    }
}

type PreparedGpu = (GpuContext, Box<dyn FnOnce() -> Painter + Send>);

fn open_gpu(descriptor: wgpu::InstanceDescriptor) -> GpuContext {
    let instance = wgpu::Instance::new(descriptor);
    let (adapter, device, queue) = pollster::block_on(crate::paint::gpu::open(
        &instance,
        wgpu::PowerPreference::default(),
        None,
    ))
    .unwrap_or_else(|e| super::fatal(format!("no GPU device: {e}")));
    GpuContext {
        instance,
        adapter,
        device,
        queue,
    }
}

struct App {
    opening: Option<crate::platform::OpeningWindow>,
    gpu: Option<std::thread::JoinHandle<PreparedGpu>>,
    state: Option<WindowState>,
    bundle: &'static [u8],
    proxy: EventLoopProxy<UserEvent>,
    /// Links to the app's schemes. One that is there when the window opens
    /// is the app's initial URL, and the later ones are events.
    links: mpsc::Receiver<String>,
    probe: Option<Probe>,
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(opening) = self.opening.take() else {
            return;
        };
        let (window, a11y) = opening.resume(event_loop, self.proxy.clone());
        let physical = window.inner_size();
        let scale = window.scale_factor();

        let (gpu, prepared) = match self.gpu.take() {
            Some(worker) => {
                let (gpu, finish) = worker
                    .join()
                    .unwrap_or_else(|_| super::fatal("GPU startup thread failed"));
                (gpu, Some(finish))
            }
            None => (
                open_gpu(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
                    event_loop.owned_display_handle(),
                ))),
                None,
            ),
        };
        let GpuContext {
            instance,
            adapter,
            device,
            queue,
        } = gpu;
        let surface = instance
            .create_surface(window.clone())
            .unwrap_or_else(|e| super::fatal(format!("create window surface: {e}")));
        let format = crate::paint::gpu::TARGET_FORMAT;
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: physical.width.max(1),
            height: physical.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
            desired_maximum_frame_latency: surface_frame_latency(),
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        // wgpu reports a session that cannot show a window (Windows with nobody
        // logged on, for one) here, and panics unless a scope takes it.
        let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
        configure_surface(&surface, &device, &surface_config);
        if let Some(e) = pollster::block_on(errors.pop()) {
            super::fatal(format!(
                "the window cannot be drawn to in this session: {e}"
            ));
        }

        let mut painter = match prepared {
            Some(finish) => finish(),
            None => Painter::new(&device, format),
        };
        painter.install_scene_device(
            device.clone(),
            queue.clone(),
            adapter.clone(),
            instance.clone(),
        );
        let (rt, fabric) = boot(
            self.bundle,
            painter.font_system.clone(),
            physical.width as f64 / scale,
            physical.height as f64 / scale,
            scale,
            |modules| {
                let proxy = self.proxy.clone();
                // Fails only once the loop has ended.
                modules.set_wake(move || drop(proxy.send_event(UserEvent::NativeModule)));
                modules.use_system_clipboard();
                #[cfg(feature = "secrets")]
                modules.use_system_secrets();
                modules.show_dialogs_over(window.clone());
                match crate::assets::data_dir() {
                    Some(dir) => modules.keep_data_in(dir),
                    None => log::warn!("no folder for the app's data: it is lost on exit"),
                }
                let system = &modules.system;
                system.set_dark(window.theme() == Some(Theme::Dark), modules.host());
                if let Some(locale) = sys_locale::get_locale() {
                    *system.locale.borrow_mut() = locale;
                }
                *system.initial_url.borrow_mut() = self.links.try_recv().ok();
            },
        )
        .unwrap_or_else(|e| super::fatal(format!("window: {e}")));
        painter.image_pipeline.set_host(rt.modules().host().clone());
        let webviews = crate::webview::WebViews::new();

        self.state = Some(WindowState {
            shared: Shared {
                rt,
                fabric,
                painter,
                device,
                queue,
            },
            surface,
            surface_config,
            pace: frame_latency_adapts().then(Default::default),
            hits: Vec::new(),
            cursor: (0.0, 0.0),
            occluded: false,
            draw_count: 0,
            first_frame_presented: false,
            surface_timeouts: 0,
            surface_occlusions: 0,
            surface_retry_at: None,
            instance,
            window,
            webviews,
            modifiers: winit::keyboard::ModifiersState::empty(),
            press: None,
            selecting: None,
            clicks: input::ClickCount::default(),
            cursor_icon: 0,
            ime_target: None,
            a11y,
        });
        if let Some(state) = &mut self.state {
            state.window.focus_window();
            // The window may already be visible. Paint its mounted content
            // before AppKit finishes the first turn of the event loop.
            if crate::platform::ready_to_draw(&state.window) {
                state.shared.rt.pump();
                let fabric = &state.shared.fabric;
                if fabric
                    .state
                    .borrow()
                    .nodes
                    .contains_key(&crate::fabric::ROOT_TAG)
                {
                    state.draw();
                    state.pump_webviews();
                }
            }
            state.window.request_redraw();
        }
        log::info!("window-runtime-ready");
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(state) = &mut self.state else {
            return;
        };
        state.a11y.process_event(&state.window, &event);
        match event {
            // A window moved to a screen of another density need not change
            // its size in pixels, so either event can come alone.
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                state.fit_window();
            }
            WindowEvent::Ime(ref event) => {
                input::handle_ime(&state.shared.fabric, &state.shared.rt, event);
                if state.shared.fabric.state.borrow().dirty {
                    state.window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = state.window.scale_factor();
                state.cursor = ((position.x / scale) as f32, (position.y / scale) as f32);
                let (x, y) = state.cursor;
                if let Some(drag) = state.selecting {
                    let mut fabric = state.shared.fabric.state.borrow_mut();
                    fabric.drag_text(drag, [x, y]);
                }
                let (fabric, rt) = (&state.shared.fabric, &state.shared.rt);
                let under = state.hit_at(x, y).map(|h| h.id as i32);
                let press = state.press.as_mut();
                let cursor = input::pointer_moved(fabric, rt, &state.hits, under, press, [x, y]);
                if cursor != state.cursor_icon {
                    state.cursor_icon = cursor;
                    state.window.set_cursor(input::cursor_icon(cursor));
                }
                if state.shared.fabric.state.borrow().dirty {
                    state.window.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                let (x, y) = state.cursor;
                input::pointer_left(&state.shared.fabric, &state.shared.rt, [x, y]);
                if state.shared.fabric.state.borrow().dirty {
                    state.window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy, smooth) =
                    input::wheel_delta(delta, state.window.scale_factor() as f32);
                if let Some(tag) = state.scene_tag_at_cursor() {
                    state.shared.rt.emit(
                        "RNGPUSceneInput",
                        &serde_json::json!({"tag":tag,"type":"wheel","dy":dy}),
                    );
                    state.window.request_redraw();
                    return;
                }
                // Scrolls the topmost RN ScrollView under the cursor.
                // Wheel-up (positive dy here) moves the offset toward
                // the start.
                if input::handle_wheel(
                    &state.shared.fabric,
                    &state.shared.rt,
                    &state.hits,
                    state.cursor,
                    (-dx, -dy),
                    smooth,
                ) {
                    state.window.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: press_state,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = state.cursor;
                let hit = state.hit_at(x, y).map(|h| (h.id, h.input));
                let down = press_state == ElementState::Pressed;
                state.selecting = None;

                // Host-drawn widgets (Switch) toggle on the click itself.
                if down {
                    if let Some((tag, _)) = hit {
                        if input::activate_widget(
                            &state.shared.fabric,
                            &state.shared.rt,
                            &state.hits,
                            tag as i32,
                        ) {
                            input::set_focus(
                                &state.shared.fabric,
                                &state.shared.rt,
                                Some(tag as i32),
                            );
                            state.window.request_redraw();
                            return;
                        }
                    }
                }

                if down {
                    let clicks = state.clicks.press(Instant::now(), [x, y]);
                    // The input method starts over at the new caret.
                    if input::finish_composing(&state.shared.fabric, &state.shared.rt) {
                        state.stop_ime();
                    }
                    let target = match hit {
                        Some((tag, true)) => Some(tag as i32),
                        _ => None,
                    };
                    let under = hit.map(|(tag, _)| tag as i32);
                    let fabric = &state.shared.fabric;
                    let extend = state.modifiers.shift_key()
                        && under.is_some_and(|tag| fabric.state.borrow().has_selection_in(tag));
                    input::set_focus(fabric, &state.shared.rt, target);
                    let mut fabric = fabric.state.borrow_mut();
                    state.selecting = fabric.press_text(under, [x, y], clicks, extend);
                }
                let (fabric, rt) = (&state.shared.fabric, &state.shared.rt);
                let under = hit.map(|(tag, _)| tag as i32);
                if down {
                    state.press =
                        under.map(|tag| input::Press::start(fabric, rt, &state.hits, tag, [x, y]));
                } else if let Some(press) = state.press.take() {
                    press.release(fabric, rt, &state.hits, under, [x, y]);
                }
                if state.shared.fabric.state.borrow().dirty {
                    state.window.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                state.modifiers = m.state();
            }
            // Cmd+R (Ctrl+R elsewhere) reloads a development shell (dev.rs).
            #[cfg(feature = "dev")]
            WindowEvent::KeyboardInput { ref event, .. }
                if event.state == ElementState::Pressed
                    && crate::dev::reload_requested(&event.logical_key, state.modifiers) =>
            {
                crate::dev::reload()
            }
            WindowEvent::KeyboardInput { ref event, .. } if state.scene_key(event) => {
                state.window.request_redraw();
            }
            WindowEvent::Focused(focused) => {
                if let Some(press) = state.press.take_if(|_| !focused) {
                    let (x, y) = state.cursor;
                    press.cancel(&state.shared.fabric, &state.shared.rt, [x, y]);
                }
                let modules = state.shared.rt.modules();
                modules.system.set_focused(focused, modules.host());
                if !focused && crate::viewport::scene_provider::registered() {
                    let tag = state.shared.fabric.state.borrow().focused();
                    if let Some(tag) = tag {
                        state.shared.rt.emit(
                            "RNGPUSceneInput",
                            &serde_json::json!({"tag":tag,"type":"blur"}),
                        );
                    }
                }
            }
            WindowEvent::ThemeChanged(theme) => {
                let modules = state.shared.rt.modules();
                modules
                    .system
                    .set_dark(theme == Theme::Dark, modules.host());
            }
            // Until it is done, keys belong to the input method. Not every
            // platform keeps them from the window.
            WindowEvent::KeyboardInput { .. } if state.is_composing() => {}
            WindowEvent::KeyboardInput { event, .. } => {
                let input = input::KeyInput {
                    logical: event.logical_key,
                    physical: event.physical_key,
                    text: event.text,
                    mods: state.modifiers,
                    down: event.state == ElementState::Pressed,
                    repeat: event.repeat,
                };
                let (fabric, rt) = (&state.shared.fabric, &state.shared.rt);
                input::handle_key_input(fabric, rt, &state.hits, &input);
                if state.shared.fabric.state.borrow().dirty {
                    state.window.request_redraw();
                }
            }
            WindowEvent::Occluded(occluded) => {
                state.occluded = occluded;
                let modules = state.shared.rt.modules();
                modules.system.set_occluded(occluded, modules.host());
                if !occluded {
                    state.surface_retry_at = None;
                    state.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                state.draw();
                if state.pump_webviews() && !state.occluded && state.surface_retry_at.is_none() {
                    state.window.request_redraw();
                }
                let timer_deadline = state.shared.rt.next_timer_deadline();
                if let Some(deadline) = timer_deadline {
                    event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
                }
            }
            WindowEvent::CloseRequested => event_loop.exit(),
            _ => {}
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        use accesskit::Action;
        use accesskit_winit::WindowEvent as A;
        let Some(state) = &mut self.state else {
            return;
        };
        let event = match event {
            UserEvent::Accessibility(event) => event,
            UserEvent::NativeModule => return,
            UserEvent::Link => {
                for url in self.links.try_iter() {
                    state
                        .shared
                        .rt
                        .emit("url", &serde_json::json!({ "url": url }));
                }
                state.window.focus_window();
                return;
            }
        };
        match event.window_event {
            A::InitialTreeRequested => state.update_a11y(),
            A::ActionRequested(req) => {
                let Some(tag) = a11y::tag_of(req.target_node) else {
                    return;
                };
                let (fabric, rt) = (&state.shared.fabric, &state.shared.rt);
                // The technology may act on a tree older than this frame.
                let reachable =
                    input::hit_of(input::top_layer(&state.hits), tag).is_some_and(|h| h.focusable);
                match req.action {
                    Action::Focus if reachable => input::set_focus(fabric, rt, Some(tag)),
                    Action::Click if reachable => {
                        input::activate(fabric, rt, &state.hits, tag);
                    }
                    _ => {}
                }
                state.window.request_redraw();
            }
            A::AccessibilityDeactivated => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(state) = &mut self.state else {
            return;
        };
        let images_loaded = state.shared.rt.pump().repaint;
        let webviews_want_frame = state.pump_webviews();
        let dirty = state.shared.fabric.state.borrow().dirty;
        let animating = super::wants_frames(&state.shared.fabric);
        let retry_at = state.surface_retry_at;
        let retry_ready = retry_at.is_none_or(|at| Instant::now() >= at);
        let now = Instant::now();
        let frame_due = state.shared.painter.image_pipeline.next_frame_due(now);
        let animation_due = frame_due.is_some_and(|at| at <= now);
        if !state.occluded
            && retry_ready
            && (dirty
                || images_loaded
                || webviews_want_frame
                || animating
                || animation_due
                || state.shared.rt.frame_requested()
                || retry_at.is_some())
        {
            state.window.request_redraw();
        }
        let mut deadline = state.shared.rt.next_timer_deadline();
        if !state.occluded {
            if let Some(retry) = retry_at.filter(|_| !retry_ready) {
                deadline = Some(deadline.map_or(retry, |d| d.min(retry)));
            }
        }
        // An animation wakes the loop at its next frame, unless the window is
        // hidden or still waiting to retry its surface.
        if let Some(at) = frame_due.filter(|at| *at > now && !state.occluded && retry_ready) {
            deadline = Some(deadline.map_or(at, |d| d.min(at)));
        }
        if let Some(probe) = &mut self.probe {
            if probe.tick(state) {
                event_loop.exit();
                return;
            }
            let tick = probe.next_tick();
            deadline = Some(deadline.map_or(tick, |d| d.min(tick)));
        }
        match deadline {
            Some(deadline) => event_loop.set_control_flow(ControlFlow::WaitUntil(deadline)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}

/// Opens the window and runs the app in it, until it is closed. `url` is the
/// link the app was started with.
pub fn run(bundle: &'static [u8], url: Option<String>) {
    // Overlap device and pipeline creation with launch. A registered
    // provider's device requirements callback stays on the main thread.
    let gpu = if crate::platform::PREPARE_GPU_EARLY
        && !crate::viewport::scene_provider::registered()
    {
        Some(
            std::thread::Builder::new()
                .spawn(|| -> PreparedGpu {
                    let gpu = open_gpu(wgpu::InstanceDescriptor::new_without_display_handle());
                    let finish = Painter::prepare(&gpu.device, crate::paint::gpu::TARGET_FORMAT);
                    (gpu, Box::new(finish))
                })
                .unwrap_or_else(|e| super::fatal(format!("start GPU thread: {e}"))),
        )
    } else {
        None
    };
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .unwrap_or_else(|e| super::fatal(format!("create event loop: {e}")));
    let proxy = event_loop.create_proxy();
    let (sender, links) = mpsc::channel();
    if let Some(url) = url {
        let _ = sender.send(url);
    }
    let info = crate::assets::app_info();
    let schemes = info.schemes;
    if !schemes.is_empty() {
        let proxy = proxy.clone();
        // Either fails only once the loop has ended.
        crate::platform::receive_links(&schemes, move |link| {
            let _ = sender.send(link);
            let _ = proxy.send_event(UserEvent::Link);
        });
    }
    let (width, height) = info.window.map_or(SIZE, |size| (size.width, size.height));
    let window_attributes = crate::platform::identify_window(
        Window::default_attributes()
            .with_inner_size(LogicalSize::new(width, height))
            .with_title(info.name.unwrap_or_else(|| "React Native".into()))
            // AccessKit's adapter must exist before the window is first
            // shown.
            .with_visible(false)
            .with_window_icon(crate::assets::window_icon()),
    );
    let opening =
        crate::platform::OpeningWindow::new(&event_loop, proxy.clone(), window_attributes);
    let mut app = App {
        opening: Some(opening),
        gpu,
        state: None,
        bundle,
        proxy,
        links,
        probe: Probe::from_env(),
    };
    let result = event_loop.run_app(&mut app);
    let failed = app.probe.as_ref().is_some_and(|probe| probe.failed());
    drop(app);
    if let Err(e) = result {
        super::fatal(format!("event loop: {e}"));
    }
    if failed {
        std::process::exit(1);
    }
}
