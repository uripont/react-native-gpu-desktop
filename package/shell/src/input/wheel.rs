//! Wheel and smooth-scroll dispatch: route a delta to the ScrollView under
//! the pointer and emit RN's onScroll with its metrics.

use crate::fabric::FabricHost;
use crate::hermes::JsRuntime;

use super::{rect_contains, top_layer};

/// Smooth-scroll one ScrollView by a delta (wheel ticks, keys): the
/// offset eases to the target over the next frames.
pub(crate) fn scroll_node_smooth(fabric: &FabricHost, tag: i32, dx: f32, dy: f32) {
    fabric.state.borrow_mut().scroll_smooth_by(tag, dx, dy);
}

/// Scroll one ScrollView by a delta and dispatch onScroll. Returns true
/// when the offset changed.
pub(crate) fn scroll_node(fabric: &FabricHost, rt: &JsRuntime, tag: i32, dx: f32, dy: f32) -> bool {
    let scrolled = fabric.state.borrow_mut().scroll_by(tag, dx, dy);
    match scrolled {
        Some(event) => {
            fabric.dispatch_scroll(&event);
            rt.finish_turn();
            true
        }
        None => false,
    }
}

/// Route a wheel delta (logical px; positive = content moves toward
/// its end, i.e. scrolling down) at a point. Topmost first: a multiline
/// TextInput under the point scrolls its own text, and once that text is at
/// its end the wheel goes on to the ScrollView around it. Returns true when
/// an offset changed; the onScroll event is dispatched through the emitter
/// with RN's metrics.
pub(crate) fn handle_wheel(
    fabric: &FabricHost,
    rt: &JsRuntime,
    hits: &[crate::scene::HitRect],
    at: (f32, f32),
    delta: (f32, f32),
    smooth: bool,
) -> bool {
    let (x, y) = at;
    let (dx, dy) = delta;
    let under = top_layer(hits)
        .iter()
        .rev()
        .filter(|h| h.pointer && rect_contains(h.rect, x, y));
    for hit in under {
        let tag = hit.id as i32;
        if hit.input && fabric.state.borrow_mut().scroll_input_by(tag, dy) {
            return true;
        }
        if hit.scroll {
            if smooth {
                scroll_node_smooth(fabric, tag, dx, dy);
                return true;
            }
            return scroll_node(fabric, rt, tag, dx, dy);
        }
    }
    false
}
