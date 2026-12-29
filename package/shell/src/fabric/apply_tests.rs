//! Applying mutations to the retained arena, the tree queries built on
//! it, and component commands. No GPU, window or Hermes.

use super::test_support::*;
use super::{FabricState, HostEvent, MutInput, Mutation, ROOT_TAG};
use crate::input::ScrollEvent;
use serde_json::json;

fn children(s: &FabricState, tag: i32) -> Vec<i32> {
    s.nodes
        .get(&tag)
        .map(|n| n.children.clone())
        .unwrap_or_default()
}

/// Root with views 10, 11, 12 created but not yet attached.
fn three_views() -> FabricState {
    let mut s = state();
    for tag in [10, 11, 12] {
        s.apply_owned(&view(tag, [0.0, 0.0, 10.0, 10.0]));
    }
    s
}

#[test]
fn insert_attaches_children_at_their_index() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(ROOT_TAG, 11, 1));
    s.apply_owned(&insert(ROOT_TAG, 12, 1));
    assert_eq!(children(&s, ROOT_TAG), vec![10, 12, 11]);
    assert_eq!(s.nodes[&12].parent, ROOT_TAG);
}

#[test]
fn insert_past_the_end_appends() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(ROOT_TAG, 11, 99));
    assert_eq!(children(&s, ROOT_TAG), vec![10, 11]);
}

#[test]
fn reinserting_an_attached_child_moves_it_without_duplicating() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(ROOT_TAG, 11, 1));
    s.apply_owned(&insert(ROOT_TAG, 10, 1));
    assert_eq!(children(&s, ROOT_TAG), vec![11, 10]);
}

#[test]
fn moving_a_child_under_another_parent_detaches_it_from_the_old_one() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(ROOT_TAG, 11, 1));
    s.apply_owned(&insert(10, 12, 0));
    s.apply_owned(&insert(11, 12, 0));
    assert!(children(&s, 10).is_empty());
    assert_eq!(children(&s, 11), vec![12]);
    assert_eq!(s.nodes[&12].parent, 11);
}

#[test]
fn reorder_by_remove_then_insert_keeps_every_child_once() {
    let mut s = three_views();
    for (i, tag) in [10, 11, 12].into_iter().enumerate() {
        s.apply_owned(&insert(ROOT_TAG, tag, i as i32));
    }
    s.apply_owned(&remove(ROOT_TAG, 10));
    s.apply_owned(&insert(ROOT_TAG, 10, 2));
    assert_eq!(children(&s, ROOT_TAG), vec![11, 12, 10]);
}

#[test]
fn remove_detaches_the_child_but_keeps_the_node_until_deleted() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&remove(ROOT_TAG, 10));
    assert!(children(&s, ROOT_TAG).is_empty());
    assert!(s.nodes.contains_key(&10));
    assert_eq!(s.nodes[&10].parent, 0);
}

#[test]
fn removing_and_deleting_a_subtree_drops_every_node() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(10, 11, 0));
    s.apply_owned(&insert(11, 12, 0));
    s.apply_owned(&remove(ROOT_TAG, 10));
    s.apply_owned(&delete(12));
    s.apply_owned(&delete(11));
    s.apply_owned(&delete(10));
    assert!(!s.nodes.contains_key(&10));
    assert!(!s.nodes.contains_key(&11));
    assert!(!s.nodes.contains_key(&12));
    assert!(children(&s, ROOT_TAG).is_empty());
}

#[test]
fn delete_unlinks_a_still_attached_node_from_its_parent() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(ROOT_TAG, 11, 1));
    s.apply_owned(&delete(10));
    assert_eq!(children(&s, ROOT_TAG), vec![11]);
}

#[test]
fn an_insert_that_would_make_a_cycle_is_dropped() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(10, 11, 0));
    // 10 under its own child would loop the flatten walk forever.
    s.apply_owned(&insert(11, 10, 0));
    assert_eq!(children(&s, 11), Vec::<i32>::new());
    assert_eq!(children(&s, ROOT_TAG), vec![10]);
    // Nor may a node be its own parent.
    s.apply_owned(&insert(12, 12, 0));
    assert!(children(&s, 12).is_empty());
}

#[test]
fn update_keeps_children_and_applies_the_new_props() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(10, 11, 0));
    s.apply_owned(&Mutation {
        bg: RED,
        clips: true,
        cursor: 3,
        ..with_opacity(update(10, [5.0, 6.0, 70.0, 80.0]), 0.5)
    });
    let node = &s.nodes[&10];
    assert_eq!(node.children, vec![11]);
    assert_eq!(node.frame, [5.0, 6.0, 70.0, 80.0]);
    assert_eq!(node.opacity, 0.5);
    assert!(node.bg.is_some());
    assert!(node.clips);
    assert_eq!(node.cursor, 3);
}

#[test]
fn update_of_an_unknown_node_creates_it() {
    let mut s = state();
    s.apply_owned(&update(42, [1.0, 2.0, 3.0, 4.0]));
    assert_eq!(s.nodes[&42].frame, [1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn a_scroll_offset_survives_prop_updates_until_scrolling_stops() {
    let mut s = state();
    s.apply_owned(&Mutation {
        is_scroll: true,
        ..view(10, [0.0, 0.0, 100.0, 100.0])
    });
    s.nodes.get_mut(&10).unwrap().scroll = Some([0.0, 30.0]);
    s.apply_owned(&Mutation {
        is_scroll: true,
        ..update(10, [0.0, 0.0, 100.0, 100.0])
    });
    assert_eq!(s.nodes[&10].scroll, Some([0.0, 30.0]));
    s.apply_owned(&update(10, [0.0, 0.0, 100.0, 100.0]));
    assert_eq!(s.nodes[&10].scroll, None);
}

#[test]
fn root_background_is_that_of_the_first_child_to_fill_the_window() {
    let mut s = state();
    s.nodes.get_mut(&ROOT_TAG).unwrap().frame = [0.0, 0.0, 800.0, 600.0];
    let painted = |tag, frame| Mutation {
        bg: BLUE,
        ..view(tag, frame)
    };
    s.apply_owned(&painted(10, [0.0, 0.0, 800.0, 40.0]));
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    assert!(s.root_bg().is_none());
    s.apply_owned(&painted(11, [0.0, 0.0, 800.0, 600.0]));
    s.apply_owned(&insert(ROOT_TAG, 11, 1));
    assert!(s.root_bg().is_some());
    s.nodes.get_mut(&11).unwrap().opacity = 0.5;
    assert!(s.root_bg().is_none(), "it is fading out");
}

#[test]
fn ancestor_chain_and_cursor_use_the_innermost_non_auto_value() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(10, 11, 0));
    s.apply_owned(&insert(11, 12, 0));
    assert_eq!(s.ancestor_chain(12), vec![10, 11, 12]);
    s.nodes.get_mut(&10).unwrap().cursor = 3;
    assert_eq!(s.cursor_for(12), 3);
    s.nodes.get_mut(&12).unwrap().cursor = 5;
    assert_eq!(s.cursor_for(12), 5);
    assert_eq!(s.cursor_for(11), 3);
}

#[test]
fn scroll_container_is_the_nearest_scrolling_ancestor() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(10, 11, 0));
    s.apply_owned(&insert(11, 12, 0));
    assert_eq!(s.scroll_container(12), None);
    s.nodes.get_mut(&10).unwrap().scroll = Some([0.0, 0.0]);
    assert_eq!(s.scroll_container(12), Some(10));
    s.nodes.get_mut(&11).unwrap().scroll = Some([0.0, 0.0]);
    assert_eq!(s.scroll_container(12), Some(11));
}

#[test]
fn animated_props_patch_the_node_without_a_commit() {
    let mut s = three_views();
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_animated(
        10,
        &serde_json::json!({"opacity": 0.25, "backgroundColor": 0xffff_0000_i64}),
    );
    let node = &s.nodes[&10];
    assert_eq!(node.opacity, 0.25);
    assert!(node.bg.is_some());
}

#[test]
fn scroll_to_animated_eases_to_the_target_and_settles() {
    let mut s = scroll_view();
    s.scroll_to(10, 0.0, 100.0, true);
    assert!(
        s.host_events.is_empty(),
        "an eased scroll reports per frame"
    );
    assert_eq!(s.nodes[&10].scroll_target, Some([0.0, 100.0]));
    assert!(s.scroll_animating());
    for _ in 0..200 {
        if s.nodes[&10].scroll_target.is_none() {
            break;
        }
        s.step_scrolls();
    }
    assert!(s.nodes[&10].scroll_target.is_none());
    let offset = s.nodes[&10].scroll.unwrap();
    assert!((offset[1] - 100.0).abs() < 0.5, "settled at {offset:?}");
}

#[test]
fn a_focus_change_is_reported_to_flatten_as_a_full_repaint() {
    let mut s = state();
    s.apply_owned(&view(10, [0.0, 0.0, 10.0, 10.0]));
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.prepare_frame();
    s.set_focused(Some(10));
    let (_, _, unchanged) = s.prepare_frame();
    assert!(!unchanged);
}

#[test]
fn deleting_the_focused_node_clears_the_focus() {
    let mut s = three_views();
    s.set_focused(Some(10));
    s.apply_owned(&delete(11));
    assert_eq!(s.focused(), Some(10));
    s.apply_owned(&delete(10));
    assert_eq!(s.focused(), None);
}

#[test]
fn auto_focus_asks_for_the_focus_once_on_mount() {
    let mut s = state();
    let input = Some(MutInput {
        auto_focus: true,
        ..MutInput::default()
    });
    let frame = [0.0, 0.0, 100.0, 20.0];
    s.apply_owned(&Mutation {
        input: input.clone(),
        ..view(30, frame)
    });
    assert!(matches!(s.host_events[..], [HostEvent::Focus(30)]));
    s.apply_owned(&Mutation {
        input,
        ..update(30, frame)
    });
    assert_eq!(s.host_events.len(), 1);
}

/// A 100x100 ScrollView (tag 10) over 400px of content (tag 11).
fn scroll_view() -> FabricState {
    let mut s = state();
    s.apply_owned(&Mutation {
        is_scroll: true,
        clips: true,
        ..view(10, [0.0, 0.0, 100.0, 100.0])
    });
    s.apply_owned(&view(11, [0.0, 0.0, 100.0, 400.0]));
    s.apply_owned(&insert(ROOT_TAG, 10, 0));
    s.apply_owned(&insert(10, 11, 0));
    s.ensure_provider_layout();
    s
}

#[test]
fn a_scroll_command_jumps_and_queues_the_event_for_js() {
    let mut s = scroll_view();
    let args = [json!(0), json!(120), json!(false)];
    assert!(s.scroll_command(10, "scrollTo", &args));
    assert_eq!(s.nodes[&10].scroll, Some([0.0, 120.0]));
    assert!(matches!(
        s.host_events[..],
        [HostEvent::Scrolled(ScrollEvent { tag: 10, offset: [_, y], .. })] if y == 120.0
    ));
    assert!(s.scroll_command(10, "scrollToEnd", &[json!(false)]));
    assert_eq!(s.nodes[&10].scroll, Some([0.0, 300.0]));
    assert!(!s.scroll_command(10, "zoomToRect", &[]));
}

#[test]
fn the_scroll_offset_is_clamped_when_the_content_shrinks() {
    let mut s = scroll_view();
    s.scroll_to(10, 0.0, 300.0, false);
    s.apply_owned(&update(11, [0.0, 0.0, 100.0, 150.0]));
    s.host_events.clear();
    s.step_scrolls();
    assert_eq!(s.nodes[&10].scroll, Some([0.0, 50.0]));
    assert!(matches!(s.host_events[..], [HostEvent::Scrolled(_)]));
}

#[test]
fn focus_and_blur_commands_queue_host_events() {
    let mut s = three_views();
    assert!(s.focus_command(10, "focus"));
    assert!(s.focus_command(10, "blur"));
    assert!(!s.focus_command(10, "measure"));
    assert!(matches!(
        s.host_events[..],
        [HostEvent::Focus(10), HostEvent::Blur(10)]
    ));
}

#[test]
fn a_new_content_offset_scrolls_once() {
    let mut s = scroll_view();
    let props = |y: f32| Mutation {
        is_scroll: true,
        clips: true,
        content_offset: [0.0, y],
        ..update(10, [0.0, 0.0, 100.0, 100.0])
    };
    s.apply_owned(&props(120.0));
    s.step_scrolls();
    assert_eq!(s.nodes[&10].scroll, Some([0.0, 120.0]));
    // The user scrolls on, and a render with the same prop leaves that.
    s.scroll_to(10, 0.0, 200.0, false);
    s.apply_owned(&props(120.0));
    s.step_scrolls();
    assert_eq!(s.nodes[&10].scroll, Some([0.0, 200.0]));
    s.apply_owned(&props(0.0));
    s.step_scrolls();
    assert_eq!(s.nodes[&10].scroll, Some([0.0, 0.0]));
}

#[test]
fn an_animated_transform_has_an_origin_and_percentages() {
    let mut s = state();
    s.apply_owned(&Mutation {
        // The top left corner.
        transform_origin: [-50.0, -20.0],
        ..view(10, [0.0, 0.0, 100.0, 40.0])
    });
    s.apply_animated(10, &json!({ "transform": [{ "scale": 2 }] }));
    assert_eq!(
        s.nodes[&10].transform,
        Some([2.0, 0.0, 0.0, 2.0, 50.0, 20.0])
    );
    let ops = json!({ "transform": [{ "translateXPercent": 50 }, { "translateYPercent": -100 }] });
    s.apply_animated(10, &ops);
    assert_eq!(
        s.nodes[&10].transform,
        Some([1.0, 0.0, 0.0, 1.0, 50.0, -40.0])
    );
}
