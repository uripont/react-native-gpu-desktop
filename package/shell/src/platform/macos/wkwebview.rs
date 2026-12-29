//! System-browser provider on macOS: WKWebView overlaid on the wgpu
//! surface. The OS engine renders and receives input directly; this
//! provider only creates, positions, navigates, and polls instances.
//! Known limit: nothing of ours draws above a live webview.
//!
//! Navigation state is polled per sync pass instead of via a
//! WKNavigationDelegate: no ObjC subclass needed, and a poll per
//! frame is plenty for load/URL/title change events.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::NSView;
use objc2_foundation::{
    NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURLRequest, NSURL,
};
use objc2_web_kit::{
    WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::webview::{ProviderEvent, SyncCtx, SyncView, WebContentProvider};

const MESSAGE_HANDLER: &str = "rngpuMessage";
const MESSAGE_BRIDGE_JS: &str = "window.ReactNativeWebView = {postMessage: function(data) {window.webkit.messageHandlers.rngpuMessage.postMessage(String(data));}};";

struct MessageHandlerIvars {
    pending: Rc<RefCell<Vec<String>>>,
}

define_class!(
    // NSObject has no subclassing requirements. The delegate owns only its queue,
    // never the webview/content controller, so WebKit's retention creates no cycle.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = MessageHandlerIvars]
    struct MessageHandler;

    unsafe impl NSObjectProtocol for MessageHandler {}

    unsafe impl WKScriptMessageHandler for MessageHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive_message(
            &self,
            _content: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            // Match react-native-webview's string payload, on the main frame only.
            // SAFETY: `message` is the live WKScriptMessage WebKit hands
            // this callback (on the main thread, since the class is
            // MainThreadOnly); both accessors are plain property reads.
            if !unsafe { message.frameInfo().isMainFrame() } {
                return;
            }
            // SAFETY: as above.
            if let Ok(body) = unsafe { message.body() }.downcast::<NSString>() {
                self.ivars().pending.borrow_mut().push(body.to_string());
            }
        }
    }
);

impl MessageHandler {
    fn new(mtm: MainThreadMarker, pending: Rc<RefCell<Vec<String>>>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(MessageHandlerIvars { pending });
        // SAFETY: `this` is freshly allocated with its ivars set, and
        // NSObject's `init` takes no arguments and returns the
        // initialised instance, matching the inferred `Retained<Self>`.
        unsafe { msg_send![super(this), init] }
    }
}

struct Instance {
    webview: Retained<WKWebView>,
    content: Retained<WKUserContentController>,
    messages: Rc<RefCell<Vec<String>>>,
    /// Last app-declared source URI (navigate on change).
    prop_uri: String,
    attached: bool,
    hidden: bool,
    frame: [f32; 4],
    // Last observed navigation state, for change detection.
    url: String,
    title: String,
    loading: bool,
    can_go_back: bool,
    can_go_forward: bool,
    seen_first_load: bool,
}

impl Drop for Instance {
    fn drop(&mut self) {
        // Remove WebKit's retained delegate before dropping its pending queue.
        // SAFETY: `content` is the live controller this instance added
        // the handler to; instances are created and dropped on the main
        // thread (`Retained<WKWebView>` is not `Send`).
        unsafe {
            self.content
                .removeScriptMessageHandlerForName(&NSString::from_str(MESSAGE_HANDLER));
        }
        self.messages.borrow_mut().clear();
        self.webview.removeFromSuperview();
    }
}

pub struct WkWebViewProvider {
    views: HashMap<i32, Instance>,
    events: Vec<ProviderEvent>,
}

impl WkWebViewProvider {
    pub fn new() -> Self {
        WkWebViewProvider {
            views: HashMap::new(),
            events: Vec::new(),
        }
    }
}

fn parent_view(window: &winit::window::Window) -> Option<Retained<NSView>> {
    let handle = window.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::AppKit(h) => {
            let ptr = h.ns_view.as_ptr() as *mut NSView;
            // SAFETY: winit's AppKit handle is a non-null pointer to the
            // window's live NSView, valid while `window` is borrowed;
            // retaining takes our own reference for local use.
            unsafe { Retained::retain(ptr) }
        }
        _ => None,
    }
}

fn load_uri(webview: &WKWebView, uri: &str) {
    let s = NSString::from_str(uri);
    // SAFETY: `s` is a valid NSString and `webview` a live WKWebView on
    // the main thread; the request is built from a parsed URL.
    unsafe {
        if let Some(url) = NSURL::URLWithString(&s) {
            let req = NSURLRequest::requestWithURL(&url);
            webview.loadRequest(&req);
        } else {
            log::warn!("webview: cannot parse URL {uri:?}; not loading it");
        }
    }
}

fn json_escape(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

impl Instance {
    fn nav_state_json(&self) -> String {
        format!(
            "{{\"url\":{},\"title\":{},\"loading\":{},\"canGoBack\":{},\"canGoForward\":{}}}",
            json_escape(&self.url),
            json_escape(&self.title),
            self.loading,
            self.can_go_back,
            self.can_go_forward,
        )
    }

    /// Poll engine state; push change events.
    fn poll(&mut self, tag: i32, events: &mut Vec<ProviderEvent>) {
        let wv = &self.webview;
        // SAFETY: `wv` is a live WKWebView and these are read-only
        // property getters, called on the main thread.
        let (url, title, loading, back, fwd) = unsafe {
            (
                wv.URL()
                    .and_then(|u| u.absoluteString())
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
                wv.title().map(|s| s.to_string()).unwrap_or_default(),
                wv.isLoading(),
                wv.canGoBack(),
                wv.canGoForward(),
            )
        };
        let started = loading && !self.loading;
        let finished = !loading && self.loading;
        let changed = url != self.url
            || title != self.title
            || loading != self.loading
            || back != self.can_go_back
            || fwd != self.can_go_forward;
        self.url = url;
        self.title = title;
        self.loading = loading;
        self.can_go_back = back;
        self.can_go_forward = fwd;
        if started || (!self.seen_first_load && loading) {
            self.seen_first_load = true;
            events.push(ProviderEvent {
                tag,
                kind: "loadStart",
                payload_json: self.nav_state_json(),
            });
        }
        if finished {
            events.push(ProviderEvent {
                tag,
                kind: "loadEnd",
                payload_json: self.nav_state_json(),
            });
        }
        if changed {
            events.push(ProviderEvent {
                tag,
                kind: "navigationStateChange",
                payload_json: self.nav_state_json(),
            });
        }
    }
}

impl WebContentProvider for WkWebViewProvider {
    fn sync(&mut self, views: &[SyncView], ctx: &SyncCtx) {
        let window = ctx.window;
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(parent) = parent_view(window) else {
            return;
        };
        if self.views.is_empty() {
            log_native_window(&parent);
        }
        let flipped = parent.isFlipped();
        let parent_h = parent.frame().size.height;

        let mut seen: Vec<i32> = Vec::with_capacity(views.len());
        for v in views {
            seen.push(v.tag);
            let inst = self.views.entry(v.tag).or_insert_with(|| {
                // SAFETY: all unsafe calls in this closure run on the main
                // thread (`mtm` proves it) on objects created here and
                // still alive, with valid NSString/object arguments; the
                // script message handler is retained by `content`, and
                // `Instance::drop` removes it first.
                let config = unsafe { WKWebViewConfiguration::new(mtm) };
                // SAFETY: as above.
                let content = unsafe { config.userContentController() };
                let messages = Rc::new(RefCell::new(Vec::new()));
                let handler = MessageHandler::new(mtm, messages.clone());
                // SAFETY: as above.
                unsafe {
                    content.addScriptMessageHandler_name(
                        ProtocolObject::from_ref(&*handler),
                        &NSString::from_str(MESSAGE_HANDLER),
                    );
                    let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
                        WKUserScript::alloc(mtm),
                        &NSString::from_str(MESSAGE_BRIDGE_JS),
                        WKUserScriptInjectionTime::AtDocumentStart,
                        true,
                    );
                    content.addUserScript(&script);
                }
                let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
                // SAFETY: as above; `mtm.alloc()` is a fresh allocation.
                let webview =
                    unsafe { WKWebView::initWithFrame_configuration(mtm.alloc(), frame, &config) };
                load_uri(&webview, v.uri);
                Instance {
                    webview,
                    content,
                    messages,
                    prop_uri: v.uri.to_string(),
                    attached: false,
                    hidden: true,
                    frame: [0.0; 4],
                    url: String::new(),
                    title: String::new(),
                    loading: false,
                    can_go_back: false,
                    can_go_forward: false,
                    seen_first_load: false,
                }
            });

            if !inst.attached {
                parent.addSubview(&inst.webview);
                inst.attached = true;
            }
            if v.uri != inst.prop_uri {
                inst.prop_uri = v.uri.to_string();
                load_uri(&inst.webview, v.uri);
            }
            if v.rect != inst.frame {
                inst.frame = v.rect;
                let [x, y, w, h] = v.rect;
                let origin_y = if flipped {
                    y as f64
                } else {
                    parent_h - y as f64 - h as f64
                };
                let ns = NSRect::new(
                    NSPoint::new(x as f64, origin_y),
                    NSSize::new(w as f64, h as f64),
                );
                inst.webview.setFrame(ns);
            }
            if inst.hidden == v.visible {
                inst.hidden = !v.visible;
                inst.webview.setHidden(inst.hidden);
            }
            inst.poll(v.tag, &mut self.events);
        }

        // Unmounted tags: the Fabric node is gone, drop the engine.
        self.views.retain(|tag, _inst| seen.contains(tag));
    }

    fn command(&mut self, tag: i32, name: &str, args_json: &str) {
        let Some(inst) = self.views.get_mut(&tag) else {
            return;
        };
        let args: Vec<serde_json::Value> = serde_json::from_str(args_json).unwrap_or_else(|e| {
            log::warn!("webview command {name} on tag {tag}: bad args {args_json:?}: {e}");
            Vec::new()
        });
        let wv = &inst.webview;
        // The four navigation actions below are plain methods on `wv`, a
        // live WKWebView owned by `inst`, called on the main thread (the
        // provider runs only there).
        match name {
            // SAFETY: see above.
            "goBack" => unsafe {
                wv.goBack();
            },
            // SAFETY: see above.
            "goForward" => unsafe {
                wv.goForward();
            },
            // SAFETY: see above.
            "reload" => unsafe {
                wv.reload();
            },
            // SAFETY: see above.
            "stopLoading" => unsafe {
                wv.stopLoading();
            },
            "loadUrl" => {
                if let Some(url) = args.first().and_then(|v| v.as_str()) {
                    inst.prop_uri = url.to_string();
                    load_uri(wv, url);
                }
            }
            "injectJavaScript" => {
                if let Some(script) = args.first().and_then(|v| v.as_str()) {
                    // SAFETY: as above; no completion handler is passed.
                    unsafe {
                        wv.evaluateJavaScript_completionHandler(&NSString::from_str(script), None);
                    }
                }
            }
            other => log::warn!("webview: ignoring unknown command {other:?} on tag {tag}"),
        }
    }

    fn poll_events(&mut self, out: &mut Vec<ProviderEvent>) {
        out.append(&mut self.events);
        for (&tag, instance) in &self.views {
            for data in instance.messages.borrow_mut().drain(..) {
                out.push(ProviderEvent {
                    tag,
                    kind: "message",
                    payload_json: serde_json::json!({ "data": data }).to_string(),
                });
            }
        }
    }

    fn needs_pump(&self) -> bool {
        // Poll while any page is loading so load events fire promptly
        // even when the RN side is otherwise idle.
        self.views
            .values()
            .any(|v| v.loading || !v.messages.borrow().is_empty())
    }
}

/// Logged the first time the provider syncs: the native
/// window's number and occlusion state, to tell "window hidden" from "app
/// stuck". Silent unless `RNGPU_WINDOW_PROBE` is set.
fn log_native_window(parent: &NSView) {
    if std::env::var_os("RNGPU_WINDOW_PROBE").is_none() {
        return;
    }
    // Diagnostic of this host's own window, not an external UI inspector.
    // SAFETY: `-[NSView window]` returns an optional NSWindow
    // (retained here as NSObject) and takes no arguments.
    let native_window: Option<Retained<NSObject>> = unsafe { msg_send![parent, window] };
    if let Some(window) = native_window {
        // SAFETY: each selector is an argumentless NSWindow
        // property getter whose return type matches the Rust
        // type it is read into (NSInteger, NSUInteger, BOOL).
        let number: isize = unsafe { msg_send![&*window, windowNumber] };
        // SAFETY: as above.
        let state: usize = unsafe { msg_send![&*window, occlusionState] };
        // SAFETY: as above.
        let minimized: bool = unsafe { msg_send![&*window, isMiniaturized] };
        // SAFETY: as above.
        let active_space: bool = unsafe { msg_send![&*window, isOnActiveSpace] };
        // Output the developer asked for with RNGPU_WINDOW_PROBE, so it
        // bypasses RUST_LOG.
        eprintln!("probe-native-window: number={number} occlusion={state} minimized={minimized} active_space={active_space}");
    }
}
