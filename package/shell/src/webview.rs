//! Webview support: the `WebContentProvider` seam between the retained
//! Fabric tree and whatever renders web content.
//!
//! The one provider is the system browser: the OS engine (WKWebView on
//! macOS) positions a native view over the reserved rect, and nothing of
//! ours can draw above it. Other platforms have no provider, so webview
//! nodes paint their background as a placeholder.
//!
//! The manager diffs the frame's webview paint list against live
//! engine instances (create/navigate/move/hide/destroy), drains JS
//! commands (goBack, reload, ...) to the provider, and feeds provider
//! events (navigation state, load lifecycle) back through the Fabric
//! event emitters.

use crate::scene::PaintWebView;

/// One webview's place in the current frame, in logical pixels
/// relative to the window's top-left.
// Read only by a provider, which not every system has.
#[allow(dead_code)]
pub struct SyncView<'a> {
    pub tag: i32,
    /// App-declared source URI (a navigate happens when it changes).
    pub uri: &'a str,
    pub rect: [f32; 4],
    /// Zero-sized or off-list views are hidden, not destroyed: tab
    /// switching keeps engine state (the "warm" lifecycle state).
    pub visible: bool,
}

/// Host-window context for a sync pass: providers need the native
/// window to attach views to.
// Read only by a provider, which not every system has.
#[allow(dead_code)]
pub struct SyncCtx<'a> {
    pub window: &'a winit::window::Window,
}

/// An event a provider reports back to the app (through the webview
/// component's Fabric event emitter). `kind` is the un-prefixed event
/// type ("loadStart" -> JS onLoadStart via topLoadStart).
pub struct ProviderEvent {
    pub tag: i32,
    pub kind: &'static str,
    pub payload_json: String,
}

pub trait WebContentProvider {
    /// Reconcile live engine instances with this frame's webview list.
    fn sync(&mut self, views: &[SyncView], ctx: &SyncCtx);

    /// Apply a JS-dispatched command (args as a JSON array).
    fn command(&mut self, tag: i32, name: &str, args_json: &str);

    /// Drain pending events since the last poll.
    fn poll_events(&mut self, out: &mut Vec<ProviderEvent>);

    /// True when the provider wants another paint soon (engine work is
    /// in flight).
    fn needs_pump(&self) -> bool {
        false
    }
}

pub struct WebViews {
    provider: Box<dyn WebContentProvider>,
    events: Vec<ProviderEvent>,
}

impl WebViews {
    /// Instantiate the system provider when one is compiled in
    /// (`webview-system` on macOS). RNGPU_WEBVIEW=none disables it.
    /// None when no provider is available (webviews then render their
    /// background as a placeholder).
    pub fn new() -> Option<Self> {
        // Non-UTF-8 is as unusable as any other unknown value.
        let choice = std::env::var("RNGPU_WEBVIEW").unwrap_or_default();
        Self::with_choice(&choice)
    }

    /// The provider an `RNGPU_WEBVIEW` value selects: "" or "system" for
    /// the OS engine, "none" for no webviews. Unknown values disable
    /// webviews with a warning.
    fn with_choice(choice: &str) -> Option<Self> {
        let provider: Option<Box<dyn WebContentProvider>> = match choice {
            "none" => None,
            "" | "system" => crate::platform::webview_provider(),
            other => {
                log::warn!(
                    "RNGPU_WEBVIEW={other:?}: no such provider (use \"system\" or \"none\"); \
                     webviews are disabled"
                );
                None
            }
        };
        provider.map(|provider| WebViews {
            provider,
            events: Vec::new(),
        })
    }

    /// Per-frame reconcile against the flattened webview list.
    pub fn sync(&mut self, views: &[PaintWebView], ctx: &SyncCtx) {
        let sync_views: Vec<SyncView> = views
            .iter()
            .map(|v| SyncView {
                tag: v.tag,
                uri: &v.src,
                rect: v.rect,
                visible: v.rect[2] > 0.0 && v.rect[3] > 0.0 && v.opacity > 0.0,
            })
            .collect();
        self.provider.sync(&sync_views, ctx);
    }

    /// Drain queued JS commands from the Fabric state into the provider.
    pub fn run_commands(&mut self, commands: Vec<crate::fabric::WebViewCommand>) {
        for c in commands {
            self.provider.command(c.tag, &c.name, &c.args_json);
        }
    }

    /// Dispatch pending provider events through the Fabric emitters.
    /// Returns true if any event was dispatched (JS may have new work).
    pub fn dispatch_events(&mut self, fabric: &crate::fabric::FabricHost) -> bool {
        self.events.clear();
        self.provider.poll_events(&mut self.events);
        for e in &self.events {
            fabric.dispatch_component_event(e.tag, e.kind, &e.payload_json);
        }
        !self.events.is_empty()
    }

    pub fn needs_pump(&self) -> bool {
        self.provider.needs_pump()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_and_unknown_choices_disable_webviews() {
        assert!(WebViews::with_choice("none").is_none());
        assert!(WebViews::with_choice("cef").is_none());
    }
}
