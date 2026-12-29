//! Flattening the retained tree into the paint list: quads, borders,
//! radii, opacity, transforms, clipping, scroll offsets, hit targets,
//! modal layers, focus rings, shadows, widgets and text placement. The
//! tests read the flat cache directly; no GPU, window or Hermes.

use crate::fabric::test_support::*;
use crate::fabric::{
    transform_from_ops, FabricState, FlatCache, MutA11y, MutDirection, MutGradient, MutInput,
    MutOutline, MutShadow, MutStop, MutWidget, Mutation, MutationKind, PointerEvents, ROOT_TAG,
};
use crate::paint::color::Color;
use crate::scene::{BorderStyle, Clip, HitRect};

/// Attach a view under `parent` at `index`.
fn add(s: &mut FabricState, parent: i32, index: i32, m: Mutation) {
    let tag = m.tag;
    s.apply_owned(&m);
    s.apply_owned(&insert(parent, tag, index));
}

/// Flatten the current tree and return the paint lists.
fn flat(s: &mut FabricState) -> &FlatCache {
    s.ensure_provider_layout();
    s.flat
        .as_ref()
        .expect("flat cache built by ensure_provider_layout")
}

fn hit(flat: &FlatCache, id: i32) -> Option<&HitRect> {
    flat.paint.hits.iter().find(|h| h.id == id as u64)
}

#[test]
fn background_quad_sits_at_its_absolute_position() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            bg: RED,
            ..view(10, [10.0, 20.0, 100.0, 50.0])
        },
    );
    let f = flat(&mut s);
    assert_eq!(f.paint.quads.len(), 1);
    assert_eq!(f.paint.quads[0].rect, [10.0, 20.0, 100.0, 50.0]);
    assert_eq!(f.paint.quads[0].bg.0, [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn a_background_gradient_is_a_quad_that_names_its_layers() {
    let mut s = state();
    let stop = |color, at| MutStop {
        color: Some(color),
        position: at,
    };
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            gradients: vec![MutGradient::Linear {
                direction: MutDirection::Angle(180.0),
                stops: vec![
                    stop(Color([1.0, 0.0, 0.0, 1.0]), None),
                    stop(Color([0.0, 0.0, 1.0, 1.0]), None),
                ],
            }],
            ..view(10, [0.0, 0.0, 100.0, 50.0])
        },
    );
    add(
        &mut s,
        ROOT_TAG,
        1,
        Mutation {
            bg: RED,
            ..view(11, [0.0, 60.0, 10.0, 10.0])
        },
    );
    let f = flat(&mut s);
    let gradient = f.paint.quads[0].gradient;
    assert_eq!(gradient.count, 1);
    let layer = f.paint.gradients[gradient.first as usize];
    assert_eq!((layer.radial, layer.count), (0, 2));
    assert_eq!(f.paint.gradient_stops.len(), 2);
    // A plain view names no layers.
    assert_eq!(f.paint.quads[1].gradient.count, 0);
}

#[test]
fn transparent_background_emits_no_quad_but_keeps_its_hit_target() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            bg: 0x00ff_0000,
            ..view(10, [0.0, 0.0, 50.0, 50.0])
        },
    );
    let f = flat(&mut s);
    assert!(f.paint.quads.is_empty());
    assert_eq!(f.paint.hits.len(), 1);
    assert_eq!(f.paint.hits[0].id, 10);
}

#[test]
fn zero_size_view_has_no_hit_target() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            bg: RED,
            ..view(10, [5.0, 5.0, 0.0, 40.0])
        },
    );
    assert!(flat(&mut s).paint.hits.is_empty());
}

#[test]
fn uniform_border_is_one_quad_carrying_the_border_width() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            border_colors: [BLUE; 4],
            border_widths: [2.0; 4],
            ..view(10, [0.0, 0.0, 40.0, 40.0])
        },
    );
    let f = flat(&mut s);
    assert_eq!(f.paint.quads.len(), 1);
    assert_eq!(f.paint.quads[0].border.widths, [2.0; 4]);
    assert_eq!(f.paint.quads[0].border.colors[0].0, [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn a_border_keeps_the_color_width_and_style_of_each_side() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            border_colors: [RED, 0, BLUE, BLACK],
            border_widths: [1.0, 0.0, 3.0, 2.0],
            border_style: BorderStyle::Dashed,
            ..view(10, [0.0, 0.0, 100.0, 50.0])
        },
    );
    let f = flat(&mut s);
    assert_eq!(f.paint.quads.len(), 1);
    let border = f.paint.quads[0].border;
    assert_eq!(border.widths, [1.0, 0.0, 3.0, 2.0]);
    assert_eq!(border.colors.map(|c| c.to_argb()), [RED, 0, BLUE, BLACK]);
    assert_eq!(border.style, BorderStyle::Dashed);
}

#[test]
fn a_border_with_no_visible_side_emits_nothing() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            border_colors: [BLUE, 0, 0, 0],
            border_widths: [0.0, 4.0, 0.0, 0.0],
            ..view(10, [0.0, 0.0, 100.0, 50.0])
        },
    );
    assert!(flat(&mut s).paint.quads.is_empty());
}

#[test]
fn a_rounded_parent_clips_its_children_to_the_inside_of_its_border() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            clips: true,
            border_colors: [BLUE; 4],
            border_widths: [2.0; 4],
            radii: [10.0; 4],
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    add(
        &mut s,
        10,
        0,
        Mutation {
            bg: RED,
            ..view(11, [0.0, 0.0, 100.0, 100.0])
        },
    );
    let f = flat(&mut s);
    assert_eq!(f.paint.quads[0].clip, Clip::NONE);
    let clip = f.paint.quads[1].clip;
    assert_eq!((clip.rect, clip.shape), ([2.0, 2.0, 96.0, 96.0], 1));
    assert_eq!(f.paint.clips[0].rect, clip.rect);
    assert_eq!(f.paint.clips[0].radius, [8.0; 4]);
}

#[test]
fn corner_radii_reach_the_quad() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            bg: RED,
            radii: [1.0, 2.0, 3.0, 4.0],
            ..view(10, [0.0, 0.0, 40.0, 40.0])
        },
    );
    assert_eq!(flat(&mut s).paint.quads[0].radius, [1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn nested_opacity_multiplies_down_the_tree() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        with_opacity(view(10, [0.0, 0.0, 200.0, 200.0]), 0.5),
    );
    add(
        &mut s,
        10,
        0,
        with_opacity(
            Mutation {
                bg: RED,
                ..view(11, [0.0, 0.0, 10.0, 10.0])
            },
            0.5,
        ),
    );
    let quad = flat(&mut s).paint.quads[0];
    assert!(approx(quad.opacity, 0.25), "opacity {}", quad.opacity);
    assert!(s.flat.as_ref().unwrap().paint.groups.is_empty());
}

#[test]
fn a_faded_child_over_its_parents_background_makes_a_group() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        with_opacity(
            Mutation {
                bg: RED,
                ..view(10, [0.0, 0.0, 100.0, 100.0])
            },
            0.5,
        ),
    );
    add(
        &mut s,
        10,
        0,
        Mutation {
            bg: BLUE,
            ..view(11, [10.0, 10.0, 20.0, 20.0])
        },
    );
    add(
        &mut s,
        ROOT_TAG,
        1,
        Mutation {
            bg: RED,
            ..view(12, [150.0, 0.0, 10.0, 10.0])
        },
    );
    let paint = &flat(&mut s).paint;
    assert_eq!(paint.groups.len(), 1);
    let group = &paint.groups[0];
    assert_eq!(group.opacity, 0.5);
    assert_eq!(group.bounds, [0.0, 0.0, 100.0, 100.0]);
    assert_eq!((group.from, group.to), ([0, 0, 0], [2, 0, 0]));
    // Inside the group nothing is faded again; after it nothing is.
    assert!(paint.quads.iter().all(|q| q.opacity == 1.0));
}

#[test]
fn faded_children_apart_from_each_other_fold_into_their_colors() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        with_opacity(view(10, [0.0, 0.0, 200.0, 200.0]), 0.5),
    );
    for (tag, x) in [(11, 0.0), (12, 50.0)] {
        add(
            &mut s,
            10,
            0,
            Mutation {
                bg: RED,
                ..view(tag, [x, 0.0, 40.0, 40.0])
            },
        );
    }
    let paint = &flat(&mut s).paint;
    assert!(paint.groups.is_empty());
    assert!(paint.quads.iter().all(|q| q.opacity == 0.5));
}

#[test]
fn a_fade_inside_a_fade_is_a_group_relative_to_the_one_around_it() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        with_opacity(
            Mutation {
                bg: RED,
                ..view(10, [0.0, 0.0, 100.0, 100.0])
            },
            0.5,
        ),
    );
    add(
        &mut s,
        10,
        0,
        with_opacity(
            Mutation {
                bg: BLUE,
                ..view(11, [10.0, 10.0, 50.0, 50.0])
            },
            0.5,
        ),
    );
    add(
        &mut s,
        11,
        0,
        Mutation {
            bg: RED,
            ..view(12, [20.0, 20.0, 10.0, 10.0])
        },
    );
    let paint = &flat(&mut s).paint;
    // The inner group, then the one around it.
    assert_eq!(paint.groups.len(), 2);
    assert_eq!(paint.groups[0].opacity, 0.5);
    assert_eq!(paint.groups[1].opacity, 0.5);
    assert!(paint.quads.iter().all(|q| q.opacity == 1.0));
}

#[test]
fn a_masked_view_paints_its_first_child_last_as_the_mask() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            widget: Some(MutWidget::Masked),
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    for (index, bg) in [RED, BLUE].into_iter().enumerate() {
        let tag = 11 + index as i32;
        let child = Mutation {
            bg,
            ..view(tag, [0.0, 0.0, 50.0, 50.0])
        };
        add(&mut s, 10, index as i32, child);
    }
    let flat = flat(&mut s);
    assert_eq!(flat.quad_tags, [12, 11]);
    let [mask, view] = &flat.paint.groups[..] else {
        panic!("the mask, then the view");
    };
    assert!(mask.mask && !view.mask);
    assert_eq!((mask.from, mask.to), ([1, 0, 0], [2, 0, 0]));
}

#[test]
fn a_fully_faded_view_makes_no_group() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        with_opacity(
            Mutation {
                bg: RED,
                ..view(10, [0.0, 0.0, 100.0, 100.0])
            },
            0.0,
        ),
    );
    add(
        &mut s,
        10,
        0,
        Mutation {
            bg: BLUE,
            ..view(11, [10.0, 10.0, 20.0, 20.0])
        },
    );
    assert!(flat(&mut s).paint.groups.is_empty());
}

#[test]
fn a_quad_with_a_border_and_a_background_is_not_a_group() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        with_opacity(
            Mutation {
                bg: RED,
                border_widths: [2.0; 4],
                border_colors: [BLUE; 4],
                ..view(10, [0.0, 0.0, 100.0, 100.0])
            },
            0.5,
        ),
    );
    let paint = &flat(&mut s).paint;
    assert!(paint.groups.is_empty());
    assert_eq!(paint.quads[0].opacity, 0.5);
}

#[test]
fn children_are_positioned_relative_to_their_parent() {
    let mut s = state();
    add(&mut s, ROOT_TAG, 0, view(10, [100.0, 100.0, 200.0, 200.0]));
    add(
        &mut s,
        10,
        0,
        Mutation {
            bg: RED,
            ..view(11, [10.0, 10.0, 50.0, 50.0])
        },
    );
    assert_eq!(flat(&mut s).paint.quads[0].rect, [110.0, 110.0, 50.0, 50.0]);
}

#[test]
fn changed_props_change_the_emitted_quad() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            bg: RED,
            ..view(10, [0.0, 0.0, 40.0, 40.0])
        },
    );
    assert_eq!(flat(&mut s).paint.quads[0].bg.0, [1.0, 0.0, 0.0, 1.0]);
    s.apply_owned(&Mutation {
        bg: BLUE,
        ..update(10, [0.0, 0.0, 40.0, 40.0])
    });
    let f = flat(&mut s);
    assert_eq!(f.paint.quads.len(), 1);
    assert_eq!(f.paint.quads[0].bg.0, [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn leaf_update_patches_the_cached_quad() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            bg: RED,
            ..view(10, [10.0, 10.0, 50.0, 50.0])
        },
    );
    // First frame: a full build.
    let (_, _, unchanged) = s.prepare_frame();
    assert!(!unchanged);

    s.apply_owned(&Mutation {
        bg: BLUE,
        ..update(10, [10.0, 10.0, 50.0, 50.0])
    });
    let (_, _, unchanged) = s.prepare_frame();
    assert!(unchanged, "a leaf colour change keeps the shaped text");
    let quads = &s.flat.as_ref().unwrap().paint.quads;
    assert_eq!(quads.len(), 1);
    assert_eq!(quads[0].bg.0, [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn structural_change_rebuilds_the_list() {
    let mut s = state();
    add(&mut s, ROOT_TAG, 0, view(10, [0.0, 0.0, 40.0, 40.0]));
    s.prepare_frame();
    add(&mut s, ROOT_TAG, 1, view(11, [0.0, 0.0, 40.0, 40.0]));
    let (_, _, unchanged) = s.prepare_frame();
    assert!(!unchanged);
}

#[test]
fn removed_node_no_longer_appears_in_quads_or_hits() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            bg: RED,
            ..view(10, [0.0, 0.0, 40.0, 40.0])
        },
    );
    assert!(hit(flat(&mut s), 10).is_some());
    s.apply_owned(&remove(ROOT_TAG, 10));
    s.apply_owned(&delete(10));
    let f = flat(&mut s);
    assert!(f.paint.quads.is_empty());
    assert!(f.paint.hits.is_empty());
    assert!(!f.quad_tags.contains(&10));
}

#[test]
fn overflow_hidden_parent_clips_children_and_their_hit_targets() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            clips: true,
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    add(
        &mut s,
        10,
        0,
        Mutation {
            bg: RED,
            ..view(11, [50.0, 50.0, 100.0, 100.0])
        },
    );
    let f = flat(&mut s);
    assert_eq!(f.paint.quads[0].clip.rect, [0.0, 0.0, 100.0, 100.0]);
    assert_eq!(hit(f, 11).unwrap().rect, [50.0, 50.0, 50.0, 50.0]);
}

#[test]
fn a_non_clipping_parent_passes_no_clip_to_its_children() {
    let mut s = state();
    add(&mut s, ROOT_TAG, 0, view(10, [0.0, 0.0, 100.0, 100.0]));
    add(
        &mut s,
        10,
        0,
        Mutation {
            bg: RED,
            ..view(11, [50.0, 50.0, 100.0, 100.0])
        },
    );
    assert_eq!(flat(&mut s).paint.quads[0].clip, Clip::NONE);
}

#[test]
fn a_child_clipped_out_entirely_has_no_hit_target() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            clips: true,
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    add(&mut s, 10, 0, view(11, [200.0, 200.0, 10.0, 10.0]));
    let f = flat(&mut s);
    assert!(hit(f, 11).is_none());
    assert!(hit(f, 10).is_some());
}

#[test]
fn scroll_view_shifts_children_and_clamps_to_the_content() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            is_scroll: true,
            clips: true,
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    add(
        &mut s,
        10,
        0,
        Mutation {
            bg: RED,
            ..view(11, [0.0, 0.0, 100.0, 300.0])
        },
    );
    flat(&mut s);

    let offset = s.scroll_by(10, 0.0, 50.0).expect("offset changed").offset;
    assert_eq!(offset, [0.0, 50.0]);
    assert_eq!(flat(&mut s).paint.quads[0].rect[1], -50.0);

    // Content is 300 tall in a 100 viewport: the offset stops at 200.
    let offset = s.scroll_by(10, 0.0, 1000.0).expect("offset changed").offset;
    assert_eq!(offset, [0.0, 200.0]);
    let f = flat(&mut s);
    assert_eq!(f.paint.quads[0].rect[1], -200.0);
    assert_eq!(f.paint.quads[0].clip.rect, [0.0, 0.0, 100.0, 100.0]);
}

#[test]
fn hit_targets_follow_paint_order_with_children_after_their_parent() {
    let mut s = state();
    add(&mut s, ROOT_TAG, 0, view(10, [0.0, 0.0, 100.0, 100.0]));
    add(&mut s, 10, 0, view(11, [0.0, 0.0, 10.0, 10.0]));
    add(&mut s, 10, 1, view(12, [20.0, 0.0, 10.0, 10.0]));
    add(&mut s, ROOT_TAG, 1, view(13, [0.0, 0.0, 10.0, 10.0]));
    let ids: Vec<u64> = flat(&mut s).paint.hits.iter().map(|h| h.id).collect();
    assert_eq!(ids, vec![10, 11, 12, 13]);
}

#[test]
fn hit_flags_describe_the_kind_of_node() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            input: Some(MutInput::default()),
            text: Some(text("")),
            ..view(10, [0.0, 0.0, 100.0, 20.0])
        },
    );
    let pressable = |disabled: bool| MutA11y {
        focus: true,
        role: "button".into(),
        disabled,
        ..Default::default()
    };
    add(
        &mut s,
        ROOT_TAG,
        1,
        Mutation {
            a11y: Some(pressable(false)),
            ..view(11, [0.0, 30.0, 100.0, 20.0])
        },
    );
    add(
        &mut s,
        ROOT_TAG,
        2,
        Mutation {
            a11y: Some(pressable(true)),
            ..view(12, [0.0, 60.0, 100.0, 20.0])
        },
    );
    add(&mut s, ROOT_TAG, 3, view(13, [0.0, 90.0, 100.0, 20.0]));
    let f = flat(&mut s);
    assert!(hit(f, 10).unwrap().input && hit(f, 10).unwrap().focusable);
    assert!(hit(f, 11).unwrap().focusable && !hit(f, 11).unwrap().input);
    assert!(!hit(f, 12).unwrap().focusable, "disabled is not a stop");
    assert!(!hit(f, 13).unwrap().focusable, "a plain view is not a stop");
}

#[test]
fn accessibility_hidden_subtrees_leave_traversal_but_stay_hittable() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            a11y: Some(MutA11y {
                hidden: true,
                ..Default::default()
            }),
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    add(
        &mut s,
        10,
        0,
        Mutation {
            a11y: Some(MutA11y {
                focus: true,
                role: "button".into(),
                ..Default::default()
            }),
            ..view(11, [0.0, 0.0, 50.0, 50.0])
        },
    );
    let f = flat(&mut s);
    let child = hit(f, 11).expect("pointer still reaches a hidden subtree");
    assert!(!child.focusable);
}

#[test]
fn modal_layer_paints_above_the_page_and_covers_the_surface() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            bg: RED,
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    add(
        &mut s,
        ROOT_TAG,
        1,
        Mutation {
            widget: Some(MutWidget::Modal { transparent: true }),
            ..view(20, [0.0, 0.0, 0.0, 0.0])
        },
    );
    add(
        &mut s,
        20,
        0,
        Mutation {
            bg: BLUE,
            ..view(21, [10.0, 10.0, 20.0, 20.0])
        },
    );
    let f = flat(&mut s);
    assert_eq!(f.paint.quads.len(), 2);
    assert_eq!(f.paint.quads[0].bg.0, [1.0, 0.0, 0.0, 1.0], "page first");
    assert_eq!(f.paint.quads[1].bg.0, [0.0, 0.0, 1.0, 1.0], "modal above");
    // The layer starts after the page's one quad.
    assert_eq!(f.paint.layers.first(), Some(&[1, 0, 0]));
    // The modal host covers the surface so pointers cannot fall through.
    assert_eq!(hit(f, 20).unwrap().rect, [0.0, 0.0, 800.0, 600.0]);
    assert_eq!(hit(f, 21).unwrap().rect, [10.0, 10.0, 20.0, 20.0]);
}

#[test]
fn text_is_placed_inside_its_insets_and_its_block_is_handed_back() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            content_insets: [4.0, 6.0, 4.0, 6.0],
            text: Some(text("Hi")),
            ..view(10, [10.0, 20.0, 100.0, 30.0])
        },
    );
    {
        let f = flat(&mut s);
        assert_eq!(f.text_tags, vec![10]);
        assert_eq!(f.paint.texts[0].pos, [14.0, 26.0]);
        assert_eq!(f.paint.texts[0].size, [92.0, 18.0]);
    }
    let (texts, tags, _) = s.prepare_frame();
    assert_eq!(texts.len(), 1);
    assert_eq!(tags, vec![10]);
    assert!(s.nodes[&10].text.is_none(), "the block is out for painting");
    s.restore_texts(texts, &tags);
    assert!(s.nodes[&10].text.is_some());
}

#[test]
fn focused_focusable_node_gets_a_ring_and_a_plain_focused_view_does_not() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            a11y: Some(MutA11y {
                focus: true,
                role: "button".into(),
                ..Default::default()
            }),
            ..view(10, [10.0, 10.0, 40.0, 20.0])
        },
    );
    add(&mut s, ROOT_TAG, 1, view(11, [60.0, 10.0, 40.0, 20.0]));

    s.set_focused(Some(10));
    {
        let f = flat(&mut s);
        let ring: Vec<_> = f
            .paint
            .quads
            .iter()
            .zip(&f.quad_tags)
            .filter(|(q, t)| q.border.widths == [2.0; 4] && **t == 10)
            .collect();
        assert_eq!(ring.len(), 1);
        assert_eq!(ring[0].0.rect, [8.0, 8.0, 44.0, 24.0]);
    }

    s.set_focused(Some(11));
    let f = flat(&mut s);
    assert!(
        !f.paint.quads.iter().any(|q| q.border.widths == [2.0; 4]),
        "a plain view takes no keyboard focus, so no ring"
    );
}

#[test]
fn shadow_is_a_blurred_quad_expanded_by_its_reach_and_offset() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            shadow: Some(MutShadow {
                argb: BLACK,
                offset: [0.0, 4.0],
                opacity: 1.0,
                radius: 5.0,
                spread: 0.0,
            }),
            ..view(10, [10.0, 10.0, 100.0, 50.0])
        },
    );
    let f = flat(&mut s);
    assert_eq!(f.paint.quads.len(), 1);
    let shadow = f.paint.quads[0];
    assert_eq!(shadow.shadow.sigma, 5.0);
    // Reach is three sigmas on every side: 15 px, shifted down by 4.
    assert!(
        rect_approx(shadow.rect, [-5.0, -1.0, 130.0, 80.0]),
        "{:?}",
        shadow.rect
    );
}

#[test]
fn an_outline_goes_around_the_box_and_over_the_children() {
    let mut s = state();
    let outlined = |offset: f32, radii: [f32; 4]| Mutation {
        radii,
        outline: Some(MutOutline {
            argb: BLACK,
            style: BorderStyle::Dashed,
            width: 2.0,
            offset,
        }),
        ..view(10, [10.0, 10.0, 100.0, 50.0])
    };
    add(&mut s, ROOT_TAG, 0, outlined(3.0, [8.0, 0.0, 8.0, 0.0]));
    add(
        &mut s,
        10,
        0,
        Mutation {
            bg: BLACK,
            ..view(11, [0.0, 0.0, 100.0, 50.0])
        },
    );
    let f = flat(&mut s);
    assert_eq!(f.quad_tags, [11, 10]);
    let outline = f.paint.quads[1];
    assert!(rect_approx(outline.rect, [5.0, 5.0, 110.0, 60.0]));
    assert_eq!(outline.border.widths, [2.0; 4]);
    assert_eq!(outline.border.style, BorderStyle::Dashed);
    assert_eq!(outline.radius, [13.0, 0.0, 13.0, 0.0]);

    // One further inside than the box is wide has nowhere to go.
    s.apply_owned(&Mutation {
        kind: MutationKind::Update,
        ..outlined(-60.0, [0.0; 4])
    });
    assert_eq!(flat(&mut s).quad_tags, [11]);
}

#[test]
fn a_fully_transparent_shadow_emits_nothing() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            shadow: Some(MutShadow {
                argb: 0x0000_0000,
                radius: 5.0,
                opacity: 1.0,
                ..Default::default()
            }),
            ..view(10, [0.0, 0.0, 100.0, 50.0])
        },
    );
    assert!(flat(&mut s).paint.quads.is_empty());
}

#[test]
fn spinner_dots_show_only_while_animating_unless_they_stay_visible() {
    let spinner = |animating: bool| Mutation {
        widget: Some(MutWidget::Spinner {
            animating,
            hides_when_stopped: true,
            color: BLACK,
            size: 20.0,
        }),
        ..view(10, [0.0, 0.0, 40.0, 40.0])
    };
    let mut s = state();
    add(&mut s, ROOT_TAG, 0, spinner(false));
    {
        let f = flat(&mut s);
        assert_eq!(
            f.paint.quads.len(),
            8,
            "eight dots, fixed for the leaf patch"
        );
        assert!(f.paint.quads.iter().all(|q| q.bg.0[3] == 0.0));
    }
    assert!(!s.spinners_animating());

    s.apply_owned(&spinner(true));
    let f = flat(&mut s);
    assert_eq!(f.paint.quads.len(), 8);
    assert!(f.paint.quads.iter().any(|q| q.bg.0[3] > 0.0));
    assert!(s.spinners_animating());
}

#[test]
fn switch_thumb_sits_on_the_right_when_on_and_is_a_widget_hit() {
    let switch = |on: bool| Mutation {
        widget: Some(MutWidget::Switch {
            on,
            disabled: false,
            on_color: 0,
            thumb_color: 0,
            off_color: 0,
        }),
        ..view(10, [0.0, 0.0, 51.0, 31.0])
    };
    let thumb_centre = |on: bool| {
        let mut s = state();
        add(&mut s, ROOT_TAG, 0, switch(on));
        let f = flat(&mut s);
        assert_eq!(f.paint.quads.len(), 2, "track and thumb");
        let thumb = f.paint.quads[1].rect;
        assert_eq!(
            hit(f, 10).unwrap().widget,
            1,
            "an enabled switch is a widget hit"
        );
        thumb[0] + thumb[2] / 2.0
    };
    let track_centre = 25.5;
    assert!(thumb_centre(true) > track_centre);
    assert!(thumb_centre(false) < track_centre);
}

#[test]
fn rotation_turns_the_box_about_its_centre() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            transform: transform_from_ops(&[serde_json::json!({"rotate": "90deg"})], [0.0; 2]),
            ..view(10, [0.0, 0.0, 200.0, 100.0])
        },
    );
    // A 200x100 box about (100, 50) turned a quarter: 100 wide, 200 tall,
    // still centred on (100, 50).
    let f = flat(&mut s);
    assert!(rect_approx(
        hit(f, 10).unwrap().rect,
        [50.0, -50.0, 100.0, 200.0]
    ));
}

#[test]
fn scale_grows_the_box_about_its_centre() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            transform: transform_from_ops(&[serde_json::json!({"scale": 2})], [0.0; 2]),
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    let f = flat(&mut s);
    assert!(rect_approx(
        hit(f, 10).unwrap().rect,
        [-50.0, -50.0, 200.0, 200.0]
    ));
}

#[test]
fn a_parent_transform_composes_down_to_its_children() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            transform: transform_from_ops(&[serde_json::json!({"translateX": 10})], [0.0; 2]),
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    add(
        &mut s,
        10,
        0,
        Mutation {
            bg: RED,
            ..view(11, [0.0, 0.0, 10.0, 10.0])
        },
    );
    let f = flat(&mut s);
    assert!(approx(f.paint.quads[0].xf[4], 10.0));
    assert!(rect_approx(
        hit(f, 11).unwrap().rect,
        [10.0, 0.0, 10.0, 10.0]
    ));
}

#[test]
fn transform_ops_compose_left_to_right_and_identity_is_none() {
    use serde_json::json;
    assert_eq!(transform_from_ops(&[], [0.0; 2]), None);
    assert_eq!(
        transform_from_ops(&[json!({"translateX": 0})], [0.0; 2]),
        None
    );
    assert_eq!(transform_from_ops(&[json!({"notAnOp": 3})], [0.0; 2]), None);
    // CSS order: scale(2) translate(5) moves the point by 5 first, then
    // doubles it, so the translation comes out as 10.
    assert_eq!(
        transform_from_ops(&[json!({"scale": 2}), json!({"translateX": 5})], [0.0; 2]),
        Some([2.0, 0.0, 0.0, 2.0, 10.0, 0.0])
    );
}

#[test]
fn animated_opacity_patches_in_place_but_animated_transform_rebuilds() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            bg: RED,
            ..view(10, [0.0, 0.0, 40.0, 40.0])
        },
    );
    s.prepare_frame();

    s.apply_animated(10, &serde_json::json!({"opacity": 0.5}));
    let (_, _, unchanged) = s.prepare_frame();
    assert!(unchanged, "a leaf opacity change patches the quad");
    assert!(approx(s.flat.as_ref().unwrap().paint.quads[0].opacity, 0.5));

    s.apply_animated(10, &serde_json::json!({"transform": [{"translateX": 5}]}));
    let (_, _, unchanged) = s.prepare_frame();
    assert!(
        !unchanged,
        "a transform moves geometry, so the list rebuilds"
    );
}

#[test]
fn pointer_events_decide_which_hit_targets_take_the_pointer() {
    // 10 > 11, with 10's mode; does each take the pointer?
    let takes = |mode: PointerEvents| {
        let mut s = state();
        let outer = Mutation {
            pointer_events: mode,
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        };
        add(&mut s, ROOT_TAG, 0, outer);
        add(&mut s, 10, 0, view(11, [0.0, 0.0, 50.0, 50.0]));
        let f = flat(&mut s);
        let pointer = |id| hit(f, id).is_some_and(|h| h.pointer);
        (pointer(10), pointer(11))
    };
    assert_eq!(takes(PointerEvents::Auto), (true, true));
    assert_eq!(takes(PointerEvents::None), (false, false));
    assert_eq!(takes(PointerEvents::BoxNone), (false, true));
    assert_eq!(takes(PointerEvents::BoxOnly), (true, false));
}

#[test]
fn a_patched_leaf_keeps_the_hit_rect_a_rebuild_would_give_it() {
    let mut s = state();
    let clip = Mutation {
        clips: true,
        ..view(10, [0.0, 0.0, 50.0, 50.0])
    };
    add(&mut s, ROOT_TAG, 0, clip);
    let leaf = Mutation {
        bg: RED,
        ..view(11, [0.0, 0.0, 20.0, 20.0])
    };
    add(&mut s, 10, 0, leaf);
    s.prepare_frame();
    s.apply_owned(&Mutation {
        bg: BLUE,
        ..update(11, [40.0, 40.0, 20.0, 20.0])
    });
    s.prepare_frame();
    let patched = hit(s.flat.as_ref().unwrap(), 11).unwrap().rect;
    s.flat = None;
    s.prepare_frame();
    assert_eq!(patched, hit(s.flat.as_ref().unwrap(), 11).unwrap().rect);
}

/// A box with text at `tag`, a sibling of what `add` puts beside it.
fn label(tag: i32, frame: [f32; 4]) -> Mutation {
    Mutation {
        text: Some(text("label")),
        ..view(tag, frame)
    }
}

fn boxed(tag: i32, frame: [f32; 4]) -> Mutation {
    Mutation {
        bg: RED,
        ..view(tag, frame)
    }
}

#[test]
fn a_view_over_earlier_text_paints_above_it() {
    let mut s = state();
    add(&mut s, ROOT_TAG, 0, label(10, [0.0, 0.0, 100.0, 20.0]));
    add(&mut s, ROOT_TAG, 1, boxed(11, [50.0, 10.0, 100.0, 20.0]));
    let f = flat(&mut s);
    assert_eq!(
        f.paint.layer_ranges(),
        vec![[(0, 0), (0, 0), (0, 1)], [(0, 1), (0, 0), (1, 1)]],
        "the box is in a layer after the text"
    );
}

#[test]
fn views_that_cover_nothing_share_a_layer() {
    let mut s = state();
    // A row's background, its text, and the next row touching it.
    add(&mut s, ROOT_TAG, 0, boxed(10, [0.0, 0.0, 100.0, 20.0]));
    add(&mut s, 10, 0, label(11, [0.0, 0.0, 100.0, 20.0]));
    add(&mut s, ROOT_TAG, 1, boxed(12, [0.0, 20.0, 100.0, 20.0]));
    add(&mut s, 12, 0, label(13, [0.0, 0.0, 100.0, 20.0]));
    // An invisible overlay hides nothing.
    add(&mut s, ROOT_TAG, 2, view(14, [0.0, 0.0, 100.0, 40.0]));
    assert!(flat(&mut s).paint.layers.is_empty());
}

#[test]
fn a_leaf_moving_over_earlier_text_rebuilds_once() {
    let mut s = state();
    add(&mut s, ROOT_TAG, 0, label(10, [0.0, 0.0, 100.0, 20.0]));
    add(&mut s, ROOT_TAG, 1, boxed(11, [0.0, 50.0, 100.0, 20.0]));
    assert!(flat(&mut s).paint.layers.is_empty());
    let moved = |y: f32| Mutation {
        kind: crate::fabric::MutationKind::Update,
        ..boxed(11, [0.0, y, 100.0, 20.0])
    };
    s.apply_owned(&moved(40.0));
    assert!(s.patch_node(11), "still clear of the text");
    s.apply_owned(&moved(10.0));
    assert!(!s.patch_node(11), "now covers it");
    s.rebuild_flat();
    assert_eq!(s.flat.as_ref().expect("rebuilt").paint.layers.len(), 1);
    s.apply_owned(&moved(12.0));
    assert!(s.patch_node(11), "its own layer absorbs the rest");
}

#[test]
fn an_underline_is_a_quad_under_its_text() {
    let mut s = state();
    let mut underlined = text("label");
    underlined.runs = vec![crate::text::TextRun {
        len: 5,
        size: 14.0,
        weight: 400,
        argb: BLACK,
        deco: 1,
        ..Default::default()
    }];
    let m = Mutation {
        text: Some(underlined),
        ..view(10, [5.0, 7.0, 100.0, 20.0])
    };
    add(&mut s, ROOT_TAG, 0, m);
    let f = flat(&mut s);
    assert_eq!(f.paint.quads.len(), 1);
    let [x, y, w, _] = f.paint.quads[0].rect;
    assert_eq!(x, 5.0);
    assert!(y > 17.0 && y < 27.0 && w > 20.0, "{y} {w}");
    assert!(f.paint.layers.is_empty(), "the text still paints above it");
}

#[test]
fn out_of_view_row_is_skipped_and_returns_when_scrolled_in() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            is_scroll: true,
            clips: true,
            ..view(10, [0.0, 0.0, 200.0, 100.0])
        },
    );
    add(&mut s, 10, 0, view(11, [0.0, 0.0, 200.0, 500.0]));
    add(&mut s, 11, 0, boxed(20, [0.0, 0.0, 200.0, 50.0]));
    add(&mut s, 20, 0, label(21, [0.0, 0.0, 200.0, 20.0]));
    add(&mut s, 11, 1, boxed(30, [0.0, 300.0, 200.0, 50.0]));
    add(&mut s, 30, 0, label(31, [0.0, 0.0, 200.0, 20.0]));

    let f = flat(&mut s);
    assert!(f.quad_tags.contains(&20) && f.text_tags.contains(&21));
    assert!(!f.quad_tags.contains(&30) && !f.text_tags.contains(&31));

    s.scroll_to(10, 0.0, 280.0, false);
    let f = flat(&mut s);
    assert!(!f.quad_tags.contains(&20) && !f.text_tags.contains(&21));
    assert!(f.quad_tags.contains(&30) && f.text_tags.contains(&31));
}

#[test]
fn overflowing_child_of_off_screen_parent_is_still_drawn() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            clips: true,
            ..view(10, [0.0, 0.0, 200.0, 100.0])
        },
    );
    // Parent sits below the clip without clipping its own children.
    add(&mut s, 10, 0, view(11, [0.0, 300.0, 100.0, 40.0]));
    // Child overflows upward back into the visible clip.
    add(&mut s, 11, 0, boxed(12, [0.0, -250.0, 50.0, 30.0]));
    // Another off-screen parent whose child reaches into view via transform.
    add(&mut s, 10, 1, view(13, [0.0, 400.0, 100.0, 40.0]));
    add(
        &mut s,
        13,
        0,
        Mutation {
            transform: transform_from_ops(&[serde_json::json!({"translateY": -350})], [0.0; 2]),
            ..boxed(14, [0.0, 0.0, 50.0, 30.0])
        },
    );

    let f = flat(&mut s);
    assert!(f.quad_tags.contains(&12));
    assert!(f.quad_tags.contains(&14));
}

#[test]
fn mutation_inside_skipped_subtree_is_applied_once_visible() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            is_scroll: true,
            clips: true,
            ..view(10, [0.0, 0.0, 200.0, 100.0])
        },
    );
    add(&mut s, 10, 0, view(11, [0.0, 0.0, 200.0, 500.0]));
    add(&mut s, 11, 0, view(20, [0.0, 300.0, 200.0, 50.0]));
    add(&mut s, 20, 0, boxed(21, [0.0, 0.0, 50.0, 20.0]));

    let (texts, tags, _) = s.prepare_frame();
    s.restore_texts(texts, &tags);
    assert!(!s.flat.as_ref().unwrap().quad_tags.contains(&21));

    // Mutate colour and add a new child while the row is skipped.
    s.apply_owned(&Mutation {
        bg: BLUE,
        ..update(21, [0.0, 0.0, 50.0, 20.0])
    });
    add(&mut s, 20, 1, label(22, [60.0, 0.0, 100.0, 20.0]));
    let (texts, tags, _) = s.prepare_frame();
    s.restore_texts(texts, &tags);
    assert!(!s.flat.as_ref().unwrap().quad_tags.contains(&21));

    s.scroll_to(10, 0.0, 280.0, false);
    let f = flat(&mut s);
    let idx = f
        .quad_tags
        .iter()
        .position(|&t| t == 21)
        .expect("mutated box appears when scrolled in");
    assert_eq!(f.paint.quads[idx].bg.0, [0.0, 0.0, 1.0, 1.0]);
    assert!(f.text_tags.contains(&22));
}

#[test]
fn off_screen_image_is_still_emitted_so_it_loads() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            is_scroll: true,
            clips: true,
            ..view(10, [0.0, 0.0, 200.0, 100.0])
        },
    );
    add(&mut s, 10, 0, view(11, [0.0, 0.0, 200.0, 600.0]));
    add(&mut s, 11, 0, view(20, [0.0, 400.0, 100.0, 100.0]));
    add(
        &mut s,
        20,
        0,
        Mutation {
            image: Some(crate::fabric::MutImage {
                source: crate::scene::ImageSource::plain("photo.png"),
                resize_mode: 0,
                tint: 0,
            }),
            ..view(21, [0.0, 0.0, 80.0, 80.0])
        },
    );

    let f = flat(&mut s);
    assert_eq!(f.paint.images.len(), 1);
    assert_eq!(f.paint.images[0].tag, Some(21));
    assert_eq!(f.paint.images[0].src.uri, "photo.png");
}

#[test]
fn skipped_leaf_moving_into_view_rebuilds_and_is_emitted() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            clips: true,
            ..view(10, [0.0, 0.0, 100.0, 100.0])
        },
    );
    add(&mut s, 10, 0, boxed(11, [0.0, 300.0, 40.0, 40.0]));

    let (texts, tags, _) = s.prepare_frame();
    s.restore_texts(texts, &tags);
    assert!(!s.flat.as_ref().unwrap().quad_tags.contains(&11));
    assert!(!s.flat.as_ref().unwrap().node_ctx.contains_key(&11));

    // A leaf update moves it into view: it must not count as patched.
    s.apply_owned(&Mutation {
        bg: BLUE,
        ..update(11, [10.0, 10.0, 40.0, 40.0])
    });
    let (texts, tags, unchanged) = s.prepare_frame();
    s.restore_texts(texts, &tags);
    assert!(
        !unchanged,
        "a previously skipped leaf must trigger a rebuild"
    );
    let f = s.flat.as_ref().unwrap();
    assert_eq!(f.quad_tags, vec![11]);
    assert_eq!(f.paint.quads[0].rect, [10.0, 10.0, 40.0, 40.0]);
    assert!(hit(f, 11).is_some());
}

#[test]
fn modal_inside_out_of_view_row_still_opens() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            is_scroll: true,
            clips: true,
            ..view(10, [0.0, 0.0, 200.0, 100.0])
        },
    );
    add(&mut s, 10, 0, view(11, [0.0, 0.0, 200.0, 600.0]));
    add(&mut s, 11, 0, boxed(20, [0.0, 400.0, 200.0, 50.0]));
    add(
        &mut s,
        20,
        0,
        Mutation {
            widget: Some(MutWidget::Modal { transparent: true }),
            ..view(21, [0.0, 0.0, 0.0, 0.0])
        },
    );
    add(&mut s, 21, 0, boxed(22, [20.0, 20.0, 100.0, 60.0]));

    let f = flat(&mut s);
    assert!(hit(f, 21).is_some_and(|h| h.modal));
    assert!(f.quad_tags.contains(&22));
    assert_eq!(hit(f, 22).unwrap().rect, [20.0, 20.0, 100.0, 60.0]);
}

#[test]
fn shadow_or_outline_reaching_into_view_keeps_off_screen_node() {
    let mut s = state();
    add(
        &mut s,
        ROOT_TAG,
        0,
        Mutation {
            clips: true,
            ..view(10, [0.0, 0.0, 200.0, 100.0])
        },
    );
    // Box is above the clip (y = -30..-10), shadow reaches down to y = +15.
    add(
        &mut s,
        10,
        0,
        Mutation {
            shadow: Some(MutShadow {
                argb: BLACK,
                offset: [0.0, 10.0],
                opacity: 1.0,
                radius: 5.0,
                spread: 0.0,
            }),
            ..view(11, [10.0, -30.0, 50.0, 20.0])
        },
    );
    // Box is below the clip (y = 110..130), outline reaches up to y = 96.
    add(
        &mut s,
        10,
        1,
        Mutation {
            outline: Some(MutOutline {
                argb: BLACK,
                style: BorderStyle::Solid,
                width: 4.0,
                offset: 10.0,
            }),
            ..view(12, [10.0, 110.0, 50.0, 20.0])
        },
    );

    let f = flat(&mut s);
    assert!(f.quad_tags.contains(&11));
    assert!(f.quad_tags.contains(&12));
}
