//! Window creation and accessibility on platforms that need a running event loop.
use std::sync::Arc;
use winit::{
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    window::{Window, WindowAttributes},
};

pub(crate) use accesskit_winit::Adapter as Accessibility;

pub(crate) struct OpeningWindow(WindowAttributes);

impl OpeningWindow {
    pub(crate) fn new<T: 'static>(
        _: &EventLoop<T>,
        _: EventLoopProxy<T>,
        attributes: WindowAttributes,
    ) -> Self {
        Self(attributes)
    }

    pub(crate) fn resume<T: From<accesskit_winit::Event> + Send + 'static>(
        self,
        event_loop: &ActiveEventLoop,
        proxy: EventLoopProxy<T>,
    ) -> (Arc<Window>, Accessibility) {
        let window = Arc::new(
            event_loop
                .create_window(self.0)
                .unwrap_or_else(|e| crate::app::fatal(format!("create window: {e}"))),
        );
        let a11y = Accessibility::with_event_loop_proxy(event_loop, &window, proxy);
        window.set_visible(true);
        (window, a11y)
    }
}

pub(crate) fn ready_to_draw(_window: &Window) -> bool {
    false
}
