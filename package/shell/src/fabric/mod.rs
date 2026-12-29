//! Rust side of the Fabric embed, over React Native's own C++ core (real
//! ShadowTree diffs with Yoga-computed frames): receives the mounting
//! mutation stream, keeps the retained node arena (the "shadow tree
//! mirror") and answers text-measurement calls with cosmic-text. The
//! arena is what `scene` flattens into paint lists.
//!
//! Submodules: `ffi` (the C++ boundary and the FabricHost handle), `wire`
//! (the C ABI structs and their conversion), `mutation` (the owned form of
//! a mounting mutation), `apply` (mutations onto the arena), `commands` (what
//! refs ask for) and `animation` (NativeAnimated direct manipulation and
//! spinner ticks). ScrollView and TextInput state on this arena lives in
//! `input`.

mod animation;
mod apply;
mod commands;
mod ffi;
pub(crate) mod mutation;
mod svg;
mod wire;

#[cfg(test)]
mod apply_tests;
#[cfg(test)]
pub(crate) mod test_support;

pub use crate::input::InputState;
pub use ffi::FabricHost;
pub use mutation::{
    MutA11y, MutDirection, MutGpuViewport, MutGradient, MutImage, MutInput, MutLength, MutOutline,
    MutRadialPosition, MutRadialSize, MutShadow, MutStop, MutText, MutWebView, MutWidget, Mutation,
    MutationKind, PointerEvents, SubmitBehavior,
};
pub use svg::SvgElement;

use std::cell::RefCell;
use std::rc::Rc;

use rustc_hash::FxHashMap;

use crate::input::TextSelection;
use crate::paint::color::Color;
use crate::scene::{affine_mul, Border, Clip, PaintList};
use crate::text::{TextBlock, TextCache};

/// Text-input event kinds (mirrors RnGpuTextEventKind in the C ABI).
#[derive(Clone, Copy, PartialEq)]
#[repr(i32)]
pub enum TextEvent {
    Focus = 0,
    Blur = 1,
    Change = 2,
    Submit = 3,
}

/// Mirrors RnGpuTouchPhase.
#[derive(Clone, Copy)]
#[repr(i32)]
pub enum TouchPhase {
    Start = 0,
    Move = 1,
    End = 2,
    Cancel = 3,
}

/// Mirrors RnGpuPointerKind.
#[derive(Clone, Copy)]
#[repr(i32)]
pub enum PointerKind {
    Move = 0,
    Leave = 1,
    Down = 2,
    Up = 3,
    Click = 4,
    Cancel = 5,
}

pub(crate) fn argb_to_color(argb: u32) -> Option<Color> {
    let a = ((argb >> 24) & 0xff) as f32 / 255.0;
    if a == 0.0 {
        return None;
    }
    Some(Color([
        ((argb >> 16) & 0xff) as f32 / 255.0,
        ((argb >> 8) & 0xff) as f32 / 255.0,
        (argb & 0xff) as f32 / 255.0,
        a,
    ]))
}

/// Retained image reference: the source is shared with the paint list
/// (Arc) so per-frame flattening never copies it.
#[derive(Clone)]
pub struct ImageRef {
    pub source: std::sync::Arc<crate::scene::ImageSource>,
    /// ImageResizeMode: 0 cover, 1 contain, 2 stretch, 3 center,
    /// 4 repeat, 5 none.
    pub resize_mode: u8,
    pub tint: u32,
}

/// Retained webview reference: the app-declared source URI. The shell's
/// webview manager owns the actual engine instance, keyed by tag.
#[derive(Clone)]
pub struct WebViewRef {
    pub uri: std::sync::Arc<str>,
}

/// A component command dispatched from JS (Fabric dispatchCommand),
/// queued until the shell's webview manager drains it.
pub struct WebViewCommand {
    pub tag: i32,
    pub name: String,
    pub args_json: String,
}

/// An action queued inside a callback from the C++ core, where the host
/// must not call back into it. `app::frame` delivers them.
pub(crate) enum HostEvent {
    /// `ref.focus()` or `autoFocus`.
    Focus(i32),
    /// `ref.blur()`, when this node still has the focus.
    Blur(i32),
    /// A `scrollTo` without animation moved this ScrollView.
    Scrolled(crate::input::ScrollEvent),
}

/// Cached summary of a node and its descendants, in the parent's content
/// coordinates (after the node's own frame offset and transform). Cleared
/// along the ancestor chain on any subtree change and recomputed lazily by
/// the flatten walk.
#[derive(Clone, Copy)]
pub(crate) struct SubtreeBounds {
    /// Bounds of everything the subtree can paint, or None when empty.
    pub(crate) rect: Option<[f32; 4]>,
    /// Subtree holds something that must still be visited while out of view
    /// (image, webview, GPU viewport, modal, spinner, or decorated text).
    pub(crate) keep_walking: bool,
}

pub struct FNode {
    pub frame: [f32; 4],
    pub content_insets: [f32; 4],
    pub bg: Option<Color>,
    pub border: Border,
    pub radii: [f32; 4],
    pub opacity: f32,
    pub text: Option<TextBlock>,
    /// The mouse selects the text.
    pub selectable: bool,
    pub img: Option<ImageRef>,
    pub input: Option<InputState>,
    pub webview: Option<WebViewRef>,
    pub gpu: Option<MutGpuViewport>,
    /// The node is an element of an SVG drawing; see `svg`.
    pub svg: Option<SvgElement>,
    /// Node clips its children to its bounds (overflow hidden/scroll,
    /// ScrollView).
    pub clips: bool,
    pub pointer_events: PointerEvents,
    /// ScrollView content offset (render-side state, like focus): the
    /// children paint shifted by -offset and wheel input adjusts it.
    pub scroll: Option<[f32; 2]>,
    /// Smooth-scroll target: while set, `step_scrolls` eases the offset
    /// toward it one display frame at a time (wheel ticks, keys,
    /// scrollTo with animated).
    pub scroll_target: Option<[f32; 2]>,
    /// The `contentOffset` prop, and whether it is still to be scrolled to.
    pub content_offset: [f32; 2],
    pub content_offset_due: bool,
    /// Last scroll activity: overlay scrollbars show for a moment
    /// after it, then fade.
    pub scroll_active_at: Option<std::time::Instant>,
    /// Accessibility semantics (None for a decorative node).
    pub a11y: Option<MutA11y>,
    /// RN `cursor` style (react::Cursor enum order; 0 = auto).
    pub cursor: u8,
    /// 2D affine transform (a, b, c, d, tx, ty; column-major 2x3) applied
    /// about the node's center, composed down the subtree by the
    /// flatten. Identity when None.
    pub transform: Option<[f32; 6]>,
    /// The point an animated transform is about, from the node's center; the
    /// one from the props has it worked in.
    pub transform_origin: [f32; 2],
    /// Drop shadow painted behind the node's box.
    pub shadow: Option<MutShadow>,
    /// A line around the node's box, painted over the node and its children.
    pub outline: Option<MutOutline>,
    /// Host-drawn widget or modal layer marker.
    pub widget: Option<MutWidget>,
    /// Background-image gradients, first layer on top.
    pub gradients: Vec<MutGradient>,
    pub children: Vec<i32>,
    pub parent: i32,
    /// Cached paint bounds and walk-required flag for this subtree.
    pub(crate) subtree: Option<SubtreeBounds>,
}

impl FNode {
    pub(crate) fn empty() -> Self {
        FNode {
            frame: [0.0; 4],
            content_insets: [0.0; 4],
            bg: None,
            border: Border::NONE,
            radii: [0.0; 4],
            opacity: 1.0,
            text: None,
            selectable: false,
            img: None,
            input: None,
            webview: None,
            gpu: None,
            svg: None,
            clips: false,
            pointer_events: PointerEvents::Auto,
            scroll: None,
            scroll_target: None,
            content_offset: [0.0; 2],
            content_offset_due: false,
            scroll_active_at: None,
            a11y: None,
            cursor: 0,
            transform: None,
            transform_origin: [0.0; 2],
            shadow: None,
            outline: None,
            widget: None,
            gradients: Vec::new(),
            children: Vec::new(),
            parent: 0,
            subtree: None,
        }
    }
}

/// react::Cursor's `text`.
const TEXT_CURSOR: u8 = 30;

/// Root shadow node tag: for surface id 1, RN uses tag 1.
pub(crate) const ROOT_TAG: i32 = 1;

/// How long overlay scrollbars stay after the last scroll activity
/// (the final third fades out).
pub(crate) const SCROLLBAR_SHOW: std::time::Duration = std::time::Duration::from_millis(1200);

/// Flattened paint state kept across frames. During steady-state
/// animation a commit typically updates one leaf node (a bar width, a
/// color); such frames patch the cached quads in place instead of
/// re-walking the tree, and skip preparing the glyphs again entirely.
#[derive(Default)]
pub struct FlatCache {
    pub paint: PaintList,
    /// Owning node tag for each entry in `paint.quads`.
    pub(crate) quad_tags: Vec<i32>,
    /// Tags of text-bearing nodes, parallel to `paint.texts`.
    pub text_tags: Vec<i32>,
    /// Where each node's own primitives start (see PaintList::finish_node).
    pub node_start: FxHashMap<i32, [usize; 3]>,
    /// Per node: the (absolute parent origin, inherited opacity,
    /// inherited clip) it was flattened with, so a leaf can be
    /// re-emitted without a traversal.
    pub(crate) node_ctx: FxHashMap<i32, ([f32; 2], f32, Clip)>,
    /// Where the focused input's caret is on the surface.
    pub(crate) caret: Option<[f32; 4]>,
    /// Per node: the composed affine it was flattened under.
    pub(crate) node_xf: FxHashMap<i32, [f32; 6]>,
    /// ModalHostView tags met during the main pass, flattened after it
    /// as top layers (drained by rebuild_flat).
    pub(crate) modal_layers: Vec<i32>,
}

#[derive(Default)]
pub struct FabricState {
    pub nodes: FxHashMap<i32, FNode>,
    pub dirty: bool,
    /// Retained layout changed since the last full rebuild or frame preparation.
    pub(crate) layout_dirty: bool,
    pub cache: TextCache,
    pub font_system: Option<Rc<RefCell<cosmic_text::FontSystem>>>,
    pub flat: Option<FlatCache>,
    /// Changes since the last paint that cannot be patched in place
    /// (structure, text, scrolling, or nodes with children).
    pub(crate) pending_complex: bool,
    /// An SVG element changed since the drawings were last written.
    pub(crate) svg_dirty: bool,
    /// Leaf geometry/color updates since the last paint.
    pub(crate) pending_updates: Vec<i32>,
    /// Focused tag: a render-side concept (the caret or focus ring
    /// paints from it; key events route to it). Any focusable node
    /// (TextInput, Pressable, ScrollView, webview) can hold it. Only
    /// `set_focused` moves it; deleting the focused node clears it.
    pub(crate) focused: Option<i32>,
    /// What is selected of a selectable text; see `input::text_select`.
    pub(crate) text_selection: Option<TextSelection>,
    /// What the host still has to tell React Native: events that came up
    /// while a call from C++ was on the stack, delivered on the next frame.
    pub(crate) host_events: Vec<HostEvent>,
    /// Component commands from JS (webview goBack/reload/...), queued
    /// until the shell's webview manager drains them per frame.
    pub webview_commands: Vec<WebViewCommand>,
    /// ActivityIndicator animation: the frame counter its dots rotate
    /// with, and whether any spinner is animating (runners then keep
    /// ticking frames).
    pub(crate) spinner_phase: u32,
    pub(crate) spinners_animating: bool,
    /// The instant the current frame is being prepared for (scrollbar
    /// fades read it; set by prepare_frame).
    pub(crate) frame_now: Option<std::time::Instant>,
}

impl FabricState {
    /// Refresh native overlay and hit geometry even when no swapchain frame can
    /// be acquired. Keep text extraction and pending mutations owned by
    /// prepare_frame; an idle provider poll does not repeat the flatten walk.
    pub fn ensure_provider_layout(&mut self) {
        if self.flat.is_none() || self.layout_dirty {
            self.rebuild_flat();
            // The next frame must prepare the texts again.
            self.pending_complex = true;
        }
    }

    /// Bring the flattened paint state up to date and move the shaped
    /// text blocks out for the painter. Returns (blocks, their tags,
    /// texts_unchanged): when the pending mutations were all leaf
    /// geometry/color updates, the cached list is patched in place and the
    /// painter can reuse its prepared text vertices wholesale.
    pub fn prepare_frame(&mut self) -> (Vec<TextBlock>, Vec<i32>, bool) {
        self.frame_now = Some(std::time::Instant::now());
        let updates = std::mem::take(&mut self.pending_updates);
        let patched = self.flat.is_some()
            && !self.pending_complex
            && updates.iter().all(|&tag| self.patch_node(tag));
        if !patched {
            self.rebuild_flat();
        }
        self.pending_complex = false;
        self.layout_dirty = false;

        // Invariant: only an existing flat cache can be patched, and it is
        // rebuilt above otherwise.
        let text_tags = self
            .flat
            .as_ref()
            .expect("flat cache exists once a frame has been prepared")
            .text_tags
            .clone();
        let mut texts = Vec::with_capacity(text_tags.len());
        for tag in &text_tags {
            // Invariant: each text tag's block is taken here and handed back
            // by restore_texts after painting, before the next prepare.
            let block = self
                .nodes
                .get_mut(tag)
                .and_then(|n| n.text.take())
                .expect("text block for a flattened tag is restored before the next prepare");
            texts.push(block);
        }
        (texts, text_tags, patched)
    }

    /// The background of the first opaque root child that fills the window:
    /// the right clear color for it, so that the antialiased edge of that
    /// quad blends into itself.
    pub fn root_bg(&self) -> Option<Color> {
        let root = self.nodes.get(&ROOT_TAG)?;
        root.children
            .iter()
            .filter_map(|t| self.nodes.get(t))
            .filter(|n| {
                n.opacity >= 1.0
                    && (0..2).all(|axis| {
                        n.frame[axis] <= 0.0
                            && n.frame[axis] + n.frame[axis + 2] >= root.frame[axis + 2]
                    })
            })
            .find_map(|n| n.bg)
    }

    pub fn focused(&self) -> Option<i32> {
        self.focused
    }

    /// A tag's ancestor chain, outermost first, ending with the tag
    /// itself (the root excluded). Pointer enter/leave dispatch diffs two
    /// chains, and cursor resolution walks one.
    pub fn ancestor_chain(&self, tag: i32) -> Vec<i32> {
        let mut chain = Vec::new();
        let mut cur = tag;
        for _ in 0..256 {
            if cur == ROOT_TAG || cur == 0 {
                break;
            }
            chain.push(cur);
            match self.nodes.get(&cur) {
                Some(n) if n.parent != cur => cur = n.parent,
                _ => break,
            }
        }
        chain.reverse();
        chain
    }

    /// The `cursor` style in effect for a tag: the innermost non-auto
    /// value along its ancestor chain (0 when none).
    pub fn cursor_for(&self, tag: i32) -> u8 {
        self.ancestor_chain(tag)
            .iter()
            .rev()
            .filter_map(|t| self.nodes.get(t))
            .find_map(|n| match n.cursor {
                0 => n.selectable.then_some(TEXT_CURSOR),
                cursor => Some(cursor),
            })
            .unwrap_or(0)
    }

    /// Move keyboard focus; a change invalidates the flat cache so the
    /// caret appears/disappears on the next paint.
    pub fn set_focused(&mut self, target: Option<i32>) {
        if target.is_some() {
            self.clear_text_selection();
        }
        if self.focused != target {
            self.focused = target;
            self.pending_complex = true;
            self.dirty = true;
            self.layout_dirty = true;
        }
    }

    /// Clear cached subtree bounds on `tag` and its ancestors. Stops once a
    /// node is already dirty, since every ancestor of a dirty node is dirty.
    pub(crate) fn invalidate_subtree(&mut self, mut tag: i32) {
        while let Some(node) = self.nodes.get_mut(&tag) {
            if node.subtree.take().is_none() {
                break;
            }
            if node.parent == 0 || node.parent == tag {
                break;
            }
            tag = node.parent;
        }
    }

    /// Return shaped blocks to their nodes after painting.
    pub fn restore_texts(&mut self, texts: Vec<TextBlock>, text_tags: &[i32]) {
        for (block, tag) in texts.into_iter().zip(text_tags) {
            if let Some(node) = self.nodes.get_mut(tag) {
                node.text = Some(block);
            } else {
                self.cache.put_block(block);
            }
        }
    }
}

/// Compose RN's transform op list (`[{translateX: 10}, {scale: 2},
/// {rotate: "45deg"}, ...]`, applied left to right about the center)
/// into a 2x3 affine (a, b, c, d, tx, ty). Identity yields None.
///
/// `size` is the node's, which `translateXPercent` and `translateYPercent`
/// (named so in prelude.js) are percentages of.
pub(crate) fn transform_from_ops(ops: &[serde_json::Value], size: [f32; 2]) -> Option<[f32; 6]> {
    let mut m = [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0];
    let angle = |v: &serde_json::Value| -> Option<f32> {
        match v {
            serde_json::Value::Number(n) => n.as_f64().map(|r| r as f32),
            serde_json::Value::String(s) => {
                if let Some(d) = s.strip_suffix("deg") {
                    d.trim().parse::<f32>().ok().map(|d| d.to_radians())
                } else if let Some(r) = s.strip_suffix("rad") {
                    r.trim().parse::<f32>().ok()
                } else {
                    s.parse::<f32>().ok()
                }
            }
            _ => None,
        }
    };
    let num = |v: &serde_json::Value| v.as_f64().map(|f| f as f32);
    for op in ops {
        let Some(obj) = op.as_object() else { continue };
        for (k, v) in obj {
            let n = match k.as_str() {
                "translateX" => num(v).map(|t| [1.0, 0.0, 0.0, 1.0, t, 0.0]),
                "translateY" => num(v).map(|t| [1.0, 0.0, 0.0, 1.0, 0.0, t]),
                "translateXPercent" => {
                    num(v).map(|t| [1.0, 0.0, 0.0, 1.0, size[0] * t / 100.0, 0.0])
                }
                "translateYPercent" => {
                    num(v).map(|t| [1.0, 0.0, 0.0, 1.0, 0.0, size[1] * t / 100.0])
                }
                "scale" => num(v).map(|s| [s, 0.0, 0.0, s, 0.0, 0.0]),
                "scaleX" => num(v).map(|s| [s, 0.0, 0.0, 1.0, 0.0, 0.0]),
                "scaleY" => num(v).map(|s| [1.0, 0.0, 0.0, s, 0.0, 0.0]),
                "rotate" | "rotateZ" => angle(v).map(|a| {
                    let (s, c) = a.sin_cos();
                    [c, s, -s, c, 0.0, 0.0]
                }),
                "skewX" => angle(v).map(|a| [1.0, 0.0, a.tan(), 1.0, 0.0, 0.0]),
                "skewY" => angle(v).map(|a| [1.0, a.tan(), 0.0, 1.0, 0.0, 0.0]),
                "matrix" => v.as_array().and_then(|a| {
                    if a.len() == 16 {
                        let f = |i: usize| a[i].as_f64().unwrap_or(0.0) as f32;
                        Some([f(0), f(1), f(4), f(5), f(12), f(13)])
                    } else {
                        None
                    }
                }),
                _ => None,
            };
            if let Some(n) = n {
                m = affine_mul(m, n);
            }
        }
    }
    let identity = [1.0f32, 0.0, 0.0, 1.0, 0.0, 0.0];
    (m != identity).then_some(m)
}
