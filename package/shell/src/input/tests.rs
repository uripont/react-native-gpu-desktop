//! Unit tests for the pure input helpers re-exported by `input`: keyboard focus
//! traversal, the scroll step each navigation key asks for, and hit
//! testing. No window or GPU is involved.

use std::time::{Duration, Instant};

use super::keyboard::KEY_SCROLL_STEP;
use super::*;
use crate::input::keys::Key;
use crate::scene::HitRect;

fn hit(id: u64, rect: [f32; 4], focusable: bool) -> HitRect {
    HitRect {
        id,
        rect,
        input: false,
        webview: false,
        focusable,
        pointer: true,
        modal: false,
        widget: 0,
        scroll: false,
    }
}

const ANY: [f32; 4] = [0.0, 0.0, 10.0, 10.0];

#[test]
fn focus_forward_visits_focusables_in_paint_order_and_wraps() {
    let hits = [
        hit(1, ANY, true),
        hit(2, ANY, false),
        hit(3, ANY, true),
        hit(4, ANY, true),
    ];
    assert_eq!(focus_step(&hits, None, true), Some(1));
    assert_eq!(focus_step(&hits, Some(1), true), Some(3));
    assert_eq!(focus_step(&hits, Some(3), true), Some(4));
    assert_eq!(focus_step(&hits, Some(4), true), Some(1));
}

#[test]
fn focus_backward_starts_from_the_last_and_wraps() {
    let hits = [hit(1, ANY, true), hit(3, ANY, true), hit(4, ANY, true)];
    assert_eq!(focus_step(&hits, None, false), Some(4));
    assert_eq!(focus_step(&hits, Some(4), false), Some(3));
    assert_eq!(focus_step(&hits, Some(1), false), Some(4));
}

#[test]
fn focus_from_a_tag_that_is_not_focusable_starts_over() {
    let hits = [hit(1, ANY, true), hit(2, ANY, false)];
    assert_eq!(focus_step(&hits, Some(2), true), Some(1));
    assert_eq!(focus_step(&hits, Some(2), false), Some(1));
}

#[test]
fn focus_with_nothing_focusable_on_screen_is_none() {
    assert_eq!(focus_step(&[hit(1, ANY, false)], None, true), None);
    assert_eq!(focus_step(&[], None, false), None);
}

#[test]
fn focus_on_a_lone_focusable_stays_put() {
    assert_eq!(focus_step(&[hit(7, ANY, true)], Some(7), true), Some(7));
    assert_eq!(focus_step(&[hit(7, ANY, true)], Some(7), false), Some(7));
}

#[test]
fn arrow_and_page_keys_scroll_by_step_or_viewport() {
    assert_eq!(
        key_scroll_delta(&Key::Down, 500.0),
        Some((0.0, KEY_SCROLL_STEP))
    );
    assert_eq!(
        key_scroll_delta(&Key::Up, 500.0),
        Some((0.0, -KEY_SCROLL_STEP))
    );
    assert_eq!(
        key_scroll_delta(&Key::Left, 500.0),
        Some((-KEY_SCROLL_STEP, 0.0))
    );
    assert_eq!(
        key_scroll_delta(&Key::Right, 500.0),
        Some((KEY_SCROLL_STEP, 0.0))
    );
    assert_eq!(key_scroll_delta(&Key::PageDown, 500.0), Some((0.0, 500.0)));
    assert_eq!(key_scroll_delta(&Key::PageUp, 500.0), Some((0.0, -500.0)));
}

#[test]
fn home_and_end_scroll_to_the_extremes() {
    assert_eq!(
        key_scroll_delta(&Key::Home, 1.0),
        Some((0.0, -f32::MAX / 4.0))
    );
    assert_eq!(
        key_scroll_delta(&Key::End, 1.0),
        Some((0.0, f32::MAX / 4.0))
    );
}

#[test]
fn other_keys_do_not_scroll() {
    assert_eq!(key_scroll_delta(&Key::Char('a'), 500.0), None);
    assert_eq!(key_scroll_delta(&Key::Enter, 500.0), None);
    assert_eq!(key_scroll_delta(&Key::Tab, 500.0), None);
}

#[test]
fn hit_at_prefers_the_topmost_region_and_includes_edges() {
    let hits = [
        hit(1, [0.0, 0.0, 100.0, 100.0], true),
        hit(2, [10.0, 10.0, 20.0, 20.0], true),
    ];
    let id_at = |x, y| hit_at(&hits, x, y).map(|h| h.id);
    assert_eq!(id_at(15.0, 15.0), Some(2), "later paint order is on top");
    assert_eq!(id_at(5.0, 5.0), Some(1));
    assert_eq!(id_at(30.0, 30.0), Some(2), "far corner is inside");
    assert_eq!(id_at(100.0, 100.0), Some(1), "far corner of the big rect");
    assert_eq!(id_at(100.5, 0.0), None);
    assert_eq!(id_at(-0.5, 5.0), None);
}

#[test]
fn pointer_transparent_regions_are_hit_through() {
    let mut overlay = hit(2, ANY, true);
    overlay.pointer = false;
    let hits = [hit(1, ANY, true), overlay];
    assert_eq!(hit_at(&hits, 5.0, 5.0).map(|h| h.id), Some(1));
}

#[test]
fn an_open_modal_hides_the_page_from_input() {
    let mut modal = hit(10, ANY, false);
    modal.modal = true;
    let hits = [hit(1, ANY, true), modal, hit(11, ANY, true)];
    let ids: Vec<u64> = top_layer(&hits).iter().map(|h| h.id).collect();
    assert_eq!(ids, [10, 11]);
    assert_eq!(focus_step(top_layer(&hits), Some(11), true), Some(11));
    assert_eq!(top_layer(&hits[..1]).len(), 1, "no modal: everything");
}

#[test]
fn quick_presses_in_one_spot_count_up_to_a_triple_click() {
    let mut clicks = ClickCount::default();
    let t = Instant::now();
    assert_eq!(clicks.press(t, [10.0, 10.0]), 1);
    assert_eq!(
        clicks.press(t + Duration::from_millis(200), [11.0, 10.0]),
        2
    );
    assert_eq!(
        clicks.press(t + Duration::from_millis(300), [10.0, 12.0]),
        3
    );
    assert_eq!(
        clicks.press(t + Duration::from_millis(400), [10.0, 10.0]),
        1,
        "a fourth press starts over"
    );
}

#[test]
fn slow_or_distant_presses_are_not_a_click_run() {
    let mut clicks = ClickCount::default();
    let t = Instant::now();
    assert_eq!(clicks.press(t, [10.0, 10.0]), 1);
    assert_eq!(
        clicks.press(t + Duration::from_millis(600), [10.0, 10.0]),
        1
    );
    assert_eq!(
        clicks.press(t + Duration::from_millis(700), [30.0, 10.0]),
        1
    );
}
