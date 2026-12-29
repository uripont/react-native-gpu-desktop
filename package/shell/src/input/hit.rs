//! Hit testing against a frame's hit rects, and activating the node found
//! (Enter/Space, an assistive technology's press, host widgets).

use crate::fabric::FabricHost;
use crate::hermes::JsRuntime;

/// The hit rect for a tag in this frame.
pub(crate) fn hit_of(hits: &[crate::scene::HitRect], tag: i32) -> Option<&crate::scene::HitRect> {
    hits.iter().rev().find(|h| h.id as i32 == tag)
}

/// Whether a point (logical px) lies inside a rect `[x, y, w, h]`, edges
/// included.
pub(crate) fn rect_contains(rect: [f32; 4], x: f32, y: f32) -> bool {
    x >= rect[0] && x <= rect[0] + rect[2] && y >= rect[1] && y <= rect[1] + rect[3]
}

/// The hits input may reach: those of the topmost open modal, else all.
/// A modal's own hit starts its layer and everything after it is above.
pub(crate) fn top_layer(hits: &[crate::scene::HitRect]) -> &[crate::scene::HitRect] {
    let start = hits.iter().rposition(|h| h.modal).unwrap_or(0);
    &hits[start..]
}

/// The topmost hit region under a point (hits are in paint order, so the
/// last match wins) that takes the pointer.
pub(crate) fn hit_at(
    hits: &[crate::scene::HitRect],
    x: f32,
    y: f32,
) -> Option<&crate::scene::HitRect> {
    hits.iter()
        .rev()
        .find(|h| h.pointer && rect_contains(h.rect, x, y))
}

/// Activate a host-drawn widget under a click or Enter/Space: a Switch
/// toggles by emitting RN's onChange with the flipped value (the app
/// then sets `value`, the controlled-component round trip UISwitch
/// makes on iOS). Returns false when the tag is not an enabled widget.
pub(crate) fn activate_widget(
    fabric: &FabricHost,
    rt: &JsRuntime,
    hits: &[crate::scene::HitRect],
    tag: i32,
) -> bool {
    let Some(h) = hit_of(hits, tag) else {
        return false;
    };
    if h.widget != 1 {
        return false;
    }
    let on = match fabric.state.borrow().nodes.get(&tag).and_then(|n| n.widget) {
        Some(crate::fabric::MutWidget::Switch {
            on,
            disabled: false,
            ..
        }) => on,
        _ => return false,
    };
    fabric.dispatch_component_event(
        tag,
        "change",
        &format!("{{\"value\":{},\"target\":{tag}}}", !on),
    );
    rt.finish_turn();
    true
}

/// Activate an element the way a click would, without a pointer:
/// Enter/Space on the focused node, or an assistive technology's press.
/// A host widget toggles; anything else gets a synthetic press at its
/// center through the same touch path a click uses. Returns false for
/// nodes that are not activatable this way (unknown, scroll containers,
/// webviews).
pub(crate) fn activate(
    fabric: &FabricHost,
    rt: &JsRuntime,
    hits: &[crate::scene::HitRect],
    tag: i32,
) -> bool {
    if activate_widget(fabric, rt, hits, tag) {
        return true;
    }
    let Some(h) = hit_of(hits, tag) else {
        return false;
    };
    if h.scroll || h.webview {
        return false;
    }
    let center = [h.rect[0] + h.rect[2] / 2.0, h.rect[1] + h.rect[3] / 2.0];
    super::click(fabric, rt, hits, tag, center);
    true
}
