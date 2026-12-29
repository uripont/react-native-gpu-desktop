//! AppKit starts input methods and their panels as soon as the window is
//! key. Defer that work until a field is focused or a key is pressed.
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    OnceLock,
};

use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use wgpu::rwh::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

// The shell has one window. Only its main-thread view uses this state.
static ENABLED: AtomicBool = AtomicBool::new(false);
static WINIT_VIEW: OnceLock<&AnyClass> = OnceLock::new();

fn view(window: &Window) -> Option<&AnyObject> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: the window owns its NSView for the duration of this borrow.
    Some(unsafe { handle.ns_view.cast().as_ref() })
}

extern "C-unwind" fn input_context(view: &AnyObject, _: Sel) -> *mut AnyObject {
    if !ENABLED.load(Relaxed) {
        return std::ptr::null_mut();
    }
    // SAFETY: the original class is saved before installing the subclass.
    unsafe { msg_send![super(view, *WINIT_VIEW.get().unwrap()), inputContext] }
}

extern "C-unwind" fn key_down(view: &AnyObject, _: Sel, event: &AnyObject) {
    // winit reads inputContext even with IME off. Handle forwarded key
    // events too, regardless of NSApplication's current event.
    ENABLED.store(true, Relaxed);
    // SAFETY: pass the same NSEvent through to the original keyDown:.
    unsafe {
        let () = msg_send![super(view, *WINIT_VIEW.get().unwrap()), keyDown: event];
    }
}

pub(super) fn defer_text_input(window: &Window) {
    let Some(view) = view(window) else { return };
    let Some(mut subclass) = ClassBuilder::new(c"RNGPUInputView", view.class()) else {
        return;
    };
    if WINIT_VIEW.set(view.class()).is_err() {
        return;
    }
    // SAFETY: same layout as the original view, no new ivars. Both
    // overrides match the NSView methods and run on the main thread.
    unsafe {
        subclass.add_method(
            sel!(inputContext),
            input_context as extern "C-unwind" fn(_, _) -> _,
        );
        subclass.add_method(sel!(keyDown:), key_down as extern "C-unwind" fn(_, _, _));
        AnyObject::set_class(view, subclass.register());
    }
}

/// A field has focus. If the view was already first responder, AppKit
/// missed its chance to activate the context when it became key.
pub(crate) fn start_text_input(window: &Window) {
    ENABLED.store(true, Relaxed);
    if !window.has_focus() {
        return;
    }
    let Some(view) = view(window) else { return };
    // SAFETY: query the live view on the main thread. Leave another
    // responder's context (for example a WebView's) alone.
    unsafe {
        let win: *mut AnyObject = msg_send![view, window];
        if win.is_null() {
            return;
        }
        let responder: *mut AnyObject = msg_send![win, firstResponder];
        if std::ptr::eq(view, responder) {
            let context: *mut AnyObject = msg_send![view, inputContext];
            let current: *mut AnyObject =
                msg_send![class!(NSTextInputContext), currentInputContext];
            if !context.is_null() && context != current {
                let () = msg_send![context, activate];
            }
        }
    }
}
