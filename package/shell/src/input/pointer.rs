//! The mouse: where it is, for hover, and what its main button does.
//!
//! React Native hears of it twice: as W3C pointer events, whose hover and
//! capture its own C++ PointerEventsProcessor works out (Pressability's
//! onHoverIn and onHoverOut ride on them), and, while the button is down,
//! as the touch its responder system runs on (Pressable, PanResponder).
//! Clicks in a row are counted here too: a second selects a word, a third
//! a line.

use std::time::{Duration, Instant};

use crate::fabric::{FabricHost, PointerKind, TouchPhase, ROOT_TAG};
use crate::hermes::JsRuntime;
use crate::scene::HitRect;

use super::hit::hit_of;

/// Longest pause between presses that still makes a run of clicks.
const CLICK_GAP: Duration = Duration::from_millis(500);
/// How far (logical px) a press may land from the last one and still count.
const CLICK_SLOP: f32 = 4.0;

/// Counts presses in a row at one spot: 1 for a single click, 2 for a
/// double, 3 for a triple, then back to 1.
#[derive(Default)]
pub(crate) struct ClickCount {
    /// When and where the last press was.
    last: Option<(Instant, [f32; 2])>,
    count: u8,
}

impl ClickCount {
    /// Records a press at `at` (logical px) and returns its click count.
    pub(crate) fn press(&mut self, now: Instant, at: [f32; 2]) -> u8 {
        let quick = self.last.is_some_and(|(then, from)| {
            now.duration_since(then) <= CLICK_GAP
                && (from[0] - at[0]).abs() <= CLICK_SLOP
                && (from[1] - at[1]).abs() <= CLICK_SLOP
        });
        self.count = if quick { self.count % 3 + 1 } else { 1 };
        self.last = Some((now, at));
        self.count
    }
}

/// The pointer moved, over the node `under` if any; `press` is the button
/// held, if it is. Returns the `cursor` style in effect there (0 = auto).
pub(crate) fn pointer_moved(
    fabric: &FabricHost,
    rt: &JsRuntime,
    hits: &[HitRect],
    under: Option<i32>,
    press: Option<&mut Press>,
    at: [f32; 2],
) -> u8 {
    // Outside the window, a drag still belongs to what it started on.
    if let Some(tag) = under.or(press.as_ref().map(|press| press.tag)) {
        let corner = corner_of(hits, tag).unwrap_or(at);
        let pressed = press.is_some();
        fabric.dispatch_pointer(tag, PointerKind::Move, pressed, at, minus(at, corner));
        rt.finish_turn();
    }
    if let Some(press) = press {
        press.moved(fabric, rt, hits, at);
    }
    under.map_or(0, |tag| fabric.state.borrow().cursor_for(tag))
}

/// The pointer left the surface: the processor emits the pending
/// leave/out events for whatever it was over.
pub(crate) fn pointer_left(fabric: &FabricHost, rt: &JsRuntime, at: [f32; 2]) {
    fabric.dispatch_pointer(ROOT_TAG, PointerKind::Leave, false, at, at);
    rt.finish_turn();
}

/// The main button, held since it went down on a node. That node gets
/// every touch event until the release, wherever the pointer goes.
pub(crate) struct Press {
    tag: i32,
    /// The node's corner; the last one known, should it unmount meanwhile.
    corner: [f32; 2],
    /// JavaScript took it for a gesture: no more touch events.
    cancelled: bool,
}

impl Press {
    pub(crate) fn start(
        fabric: &FabricHost,
        rt: &JsRuntime,
        hits: &[HitRect],
        tag: i32,
        at: [f32; 2],
    ) -> Self {
        let mut press = Self {
            tag,
            corner: corner_of(hits, tag).unwrap_or(at),
            cancelled: false,
        };
        rt.modules().touches.take_cancelled();
        fabric.dispatch_pointer(tag, PointerKind::Down, true, at, minus(at, press.corner));
        rt.finish_turn();
        press.touch(fabric, rt, TouchPhase::Start, at);
        press
    }

    fn moved(&mut self, fabric: &FabricHost, rt: &JsRuntime, hits: &[HitRect], at: [f32; 2]) {
        // It may be moving under the pointer, as something dragged does.
        if let Some(corner) = corner_of(hits, self.tag) {
            self.corner = corner;
        }
        self.touch(fabric, rt, TouchPhase::Move, at);
    }

    /// The button went up over the node `under`, if any.
    pub(crate) fn release(
        mut self,
        fabric: &FabricHost,
        rt: &JsRuntime,
        hits: &[HitRect],
        under: Option<i32>,
        at: [f32; 2],
    ) {
        let tag = under.unwrap_or(self.tag);
        let local = minus(at, corner_of(hits, tag).unwrap_or(at));
        fabric.dispatch_pointer(tag, PointerKind::Up, false, at, local);
        rt.finish_turn();
        self.touch(fabric, rt, TouchPhase::End, at);
        if under == Some(self.tag) {
            fabric.dispatch_pointer(tag, PointerKind::Click, false, at, local);
            rt.finish_turn();
        }
    }

    /// The release will not come: the window lost the focus.
    pub(crate) fn cancel(mut self, fabric: &FabricHost, rt: &JsRuntime, at: [f32; 2]) {
        let local = minus(at, self.corner);
        fabric.dispatch_pointer(self.tag, PointerKind::Cancel, false, at, local);
        rt.finish_turn();
        self.touch(fabric, rt, TouchPhase::Cancel, at);
    }

    fn touch(&mut self, fabric: &FabricHost, rt: &JsRuntime, phase: TouchPhase, at: [f32; 2]) {
        if self.cancelled {
            return;
        }
        self.cancelled = rt.modules().touches.take_cancelled();
        let phase = match self.cancelled {
            true => TouchPhase::Cancel,
            false => phase,
        };
        fabric.dispatch_touch(self.tag, phase, at, minus(at, self.corner));
        rt.finish_turn();
    }
}

/// Press and release a node at a point, for what clicks without a mouse.
pub(crate) fn click(fabric: &FabricHost, rt: &JsRuntime, hits: &[HitRect], tag: i32, at: [f32; 2]) {
    Press::start(fabric, rt, hits, tag, at).release(fabric, rt, hits, Some(tag), at);
}

/// The corner a node's own coordinates start from.
fn corner_of(hits: &[HitRect], tag: i32) -> Option<[f32; 2]> {
    hit_of(hits, tag).map(|hit| [hit.rect[0], hit.rect[1]])
}

fn minus(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
