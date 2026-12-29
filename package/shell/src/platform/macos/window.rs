//! Show the window while AppKit launches. Activation and the menu still
//! belong to winit, and the runtime starts after launch links arrive.
use std::sync::Arc;
use winit::{
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    window::{Window, WindowAttributes},
};

pub(crate) use super::accessibility::Accessibility;

pub(crate) struct OpeningWindow(Arc<Window>, Accessibility);

impl OpeningWindow {
    pub(crate) fn new<T: From<accesskit_winit::Event> + 'static>(
        event_loop: &EventLoop<T>,
        proxy: EventLoopProxy<T>,
        attributes: WindowAttributes,
    ) -> Self {
        // AppKit supports windows before run. Waiting for ActiveEventLoop
        // would serialize the window server's work with the rest of launch.
        #[allow(deprecated)]
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .unwrap_or_else(|e| crate::app::fatal(format!("create window: {e}"))),
        );
        super::text_input::defer_text_input(&window);
        let a11y = Accessibility::new(&window, move |event| {
            let _ = proxy.send_event(event.into());
        });
        window.set_visible(true);
        // SAFETY: commit the pending window transaction on the main thread.
        unsafe {
            let () = objc2::msg_send![objc2::class!(CATransaction), flush];
        }
        Self(window, a11y)
    }

    pub(crate) fn resume<T: 'static>(
        self,
        _: &ActiveEventLoop,
        _: EventLoopProxy<T>,
    ) -> (Arc<Window>, Accessibility) {
        // The window can become key before winit starts delivering events.
        let Self(window, mut a11y) = self;
        a11y.process_event(
            &window,
            &winit::event::WindowEvent::Focused(window.has_focus()),
        );
        (window, a11y)
    }
}

/// Metal refuses drawables until the window server reports visibility.
pub(crate) fn ready_to_draw(window: &Window) -> bool {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    let Ok(RawWindowHandle::AppKit(handle)) = window.window_handle().map(|h| h.as_raw()) else {
        return false;
    };
    // SAFETY: the live NSView and its window are queried on the main thread.
    unsafe {
        let view: &AnyObject = handle.ns_view.cast().as_ref();
        let window: *mut AnyObject = msg_send![view, window];
        if window.is_null() {
            return false;
        }
        let state: usize = msg_send![window, occlusionState];
        const VISIBLE: usize = 1 << 1;
        state & VISIBLE != 0
    }
}
