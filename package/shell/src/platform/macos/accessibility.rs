//! Install AccessKit before showing the window. At this point winit has
//! no ActiveEventLoop yet, so use its underlying macOS adapter directly.
use accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use accesskit_macos::SubclassingAdapter;
use accesskit_winit::{Event, WindowEvent};
use wgpu::rwh::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

pub(crate) struct Accessibility(SubclassingAdapter);

#[derive(Clone)]
struct Handler<F>(F);

impl<F: Fn(WindowEvent)> ActivationHandler for Handler<F> {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        (self.0)(WindowEvent::InitialTreeRequested);
        None
    }
}
impl<F: Fn(WindowEvent)> ActionHandler for Handler<F> {
    fn do_action(&mut self, request: ActionRequest) {
        (self.0)(WindowEvent::ActionRequested(request));
    }
}

impl Accessibility {
    pub(crate) fn new(window: &Window, send: impl Fn(Event) + Clone + 'static) -> Self {
        let window_id = window.id();
        let handler = Handler(move |window_event| {
            send(Event {
                window_id,
                window_event,
            })
        });
        let Ok(RawWindowHandle::AppKit(handle)) = window.window_handle().map(|h| h.as_raw()) else {
            crate::app::fatal("could not get the AppKit window view")
        };
        // SAFETY: winit gives us its live NSView on the main thread.
        // The adapter retains the view and restores its class on drop.
        Self(unsafe { SubclassingAdapter::new(handle.ns_view.as_ptr(), handler.clone(), handler) })
    }

    pub(crate) fn process_event(&mut self, _: &Window, event: &winit::event::WindowEvent) {
        if let winit::event::WindowEvent::Focused(focused) = event {
            if let Some(events) = self.0.update_view_focus_state(*focused) {
                events.raise();
            }
        }
    }

    pub(crate) fn update_if_active(&mut self, update: impl FnOnce() -> TreeUpdate) {
        if let Some(events) = self.0.update_if_active(update) {
            events.raise();
        }
    }
}
