//! Keyboard focus: moving it (with the blur/focus events RN expects) and
//! Tab traversal over a frame's hit rects.

use crate::fabric::{FabricHost, TextEvent};
use crate::hermes::JsRuntime;

use super::{finish_composing, hit_of, top_layer};

/// Move keyboard focus to a focusable tag (or clear it), dispatching
/// blur/focus through the emitters: TextInputs get the text-input
/// events (with the current value), anything else (a Pressable, a
/// ScrollView) gets the plain focus/blur view events. Shared by the
/// window and screenshot runners.
pub(crate) fn set_focus(fabric: &FabricHost, rt: &JsRuntime, target: Option<i32>) {
    let prev = fabric.state.borrow().focused();
    if prev == target {
        return;
    }
    finish_composing(fabric, rt);
    if let Some(tag) = prev {
        dispatch_focus_event(fabric, tag, false);
    }
    fabric.state.borrow_mut().set_focused(target);
    if let Some(tag) = target {
        dispatch_focus_event(fabric, tag, true);
    }
    rt.finish_turn();
}

/// Drop the focus when a modal has opened above the node that holds it, so
/// keys cannot act on the page behind.
pub(super) fn release_covered_focus(
    fabric: &FabricHost,
    rt: &JsRuntime,
    hits: &[crate::scene::HitRect],
) {
    let focused = fabric.state.borrow().focused();
    if focused
        .is_some_and(|tag| hit_of(hits, tag).is_some() && hit_of(top_layer(hits), tag).is_none())
    {
        set_focus(fabric, rt, None);
    }
}

/// Focus or blur event for one tag, by node kind (see set_focus).
pub(crate) fn dispatch_focus_event(fabric: &FabricHost, tag: i32, focus: bool) {
    let text = fabric.state.borrow().input_text(tag);
    match text {
        Some(text) => fabric.dispatch_text(
            tag,
            if focus {
                TextEvent::Focus
            } else {
                TextEvent::Blur
            },
            &text,
        ),
        None => fabric.dispatch_component_event(tag, if focus { "focus" } else { "blur" }, "{}"),
    }
}

/// Keyboard focus traversal over a frame's hit rects. Paint order is
/// tree order, which is the order RN's platforms (and screen readers)
/// traverse in; only `focusable` rects (RN `accessible`, inputs,
/// webviews, scrollables) take part. Returns the tag to focus next, or
/// None when nothing on screen is focusable.
pub(crate) fn focus_step(
    hits: &[crate::scene::HitRect],
    current: Option<i32>,
    forward: bool,
) -> Option<i32> {
    let list: Vec<i32> = hits
        .iter()
        .filter(|h| h.focusable)
        .map(|h| h.id as i32)
        .collect();
    if list.is_empty() {
        return None;
    }
    let idx = current.and_then(|c| list.iter().position(|&t| t == c));
    let next = match (idx, forward) {
        (None, true) => 0,
        (None, false) => list.len() - 1,
        (Some(i), true) => (i + 1) % list.len(),
        (Some(i), false) => (i + list.len() - 1) % list.len(),
    };
    Some(list[next])
}
