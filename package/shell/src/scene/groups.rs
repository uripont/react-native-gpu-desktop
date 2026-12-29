//! Opacity groups. A view's opacity fades it and its children as one, which
//! multiplying it into every color gets right only when nothing of the view
//! overlaps anything else of it. The flatten step finds out from the bounds
//! of what it painted: when something overlaps, the primitives become a
//! group the painter draws apart and fades as a whole.
//!
//! A masked view is a group too, whatever overlaps in it. What it paints
//! last is a group inside it, the mask, whose alpha cuts the rest.

use std::ops::Range;

use super::paint::{
    overlaps, rect_is_empty, union_rect, PaintGroup, PaintList, PaintQuad, PaintText,
};

/// More primitives than this are taken to overlap without comparing each
/// pair: such a view is nearly always one that does, and a group is right
/// either way.
const PAIRWISE_LIMIT: usize = 128;

/// What flatten notes when it starts a view that is faded.
pub struct GroupMark {
    from: [usize; 3],
    groups: usize,
}

/// One thing a group paints: a primitive, or a group inside it.
struct Item {
    /// Where it paints for certain, for telling whether two overlap.
    covers: [f32; 4],
    /// Everything it can paint.
    extent: [f32; 4],
    /// It paints over itself, as a text whose spans cast shadows does.
    layered: bool,
}

impl Item {
    fn plain(covers: [f32; 4], extent: [f32; 4]) -> Self {
        Item {
            covers,
            extent,
            layered: false,
        }
    }
}

/// Whether fading these as they are, each with the opacity in its own
/// color, would differ from fading what they paint together.
fn needs_group(items: &[Item]) -> bool {
    items.len() > PAIRWISE_LIMIT
        || items.iter().any(|item| item.layered)
        || items
            .iter()
            .enumerate()
            .any(|(i, a)| items[i + 1..].iter().any(|b| overlaps(a.covers, b.covers)))
}

/// Primitive indices, one range per list, that a group holds.
type Held = ([usize; 3], [usize; 3]);

fn is_held(held: &[Held], list: usize, at: usize) -> bool {
    held.iter()
        .any(|(from, to)| (from[list]..to[list]).contains(&at))
}

fn text_item(text: &PaintText) -> Item {
    Item {
        layered: text.shadow_reach.is_some(),
        ..Item::plain(text.covers(), text.extent())
    }
}

impl PaintList {
    /// Called as a faded view starts, before it emits anything.
    pub fn begin_group(&self) -> GroupMark {
        GroupMark {
            from: self.end(),
            groups: self.groups.len(),
        }
    }

    /// Called once a faded view and everything in it is emitted. `composed`
    /// is its opacity with that of the views around it, which is what the
    /// primitives were emitted with. When they overlap they turn into a
    /// group: they are made relative to the view, so the group's opacity
    /// is the only one that fades them.
    pub fn close_group(&mut self, mark: GroupMark, composed: f32) {
        self.close(mark, composed, false);
    }

    /// Called once a masked view's mask is emitted, which it is after the
    /// rest of the view, and before `close_group` for the view itself.
    pub fn close_mask(&mut self, mark: GroupMark, composed: f32) {
        self.close(mark, composed, true);
    }

    fn close(&mut self, mark: GroupMark, composed: f32, mask: bool) {
        let nested = self.top_groups(mark.groups);
        let held: Vec<Held> = nested
            .iter()
            .map(|&g| (self.groups[g].from, self.groups[g].to))
            .collect();
        let items = self.group_items(mark.from, &held, &nested);
        let masked = nested.iter().any(|&g| self.groups[g].mask);
        if !mask && !masked && !needs_group(&items) {
            return;
        }
        // A mask that paints nothing still counts: it hides everything.
        let bounds = items.iter().map(|item| item.extent).reduce(union_rect);
        let bounds = bounds.unwrap_or_default();
        // It applies everywhere the view paints, not only where it does.
        for &g in &nested {
            if self.groups[g].mask {
                self.groups[g].bounds = bounds;
            }
        }
        self.make_relative(mark.from, &held, &nested, composed);
        self.insert_layer_start(mark.from);
        let to = self.end();
        self.groups.push(PaintGroup {
            opacity: composed,
            bounds,
            from: mark.from,
            to,
            mask,
        });
        // What follows paints above the group, whatever layer it was in.
        self.start_layer(to);
    }

    /// The groups from `first` on that no other of them is inside.
    fn top_groups(&self, first: usize) -> Vec<usize> {
        let mut tops: Vec<usize> = Vec::new();
        // Inner groups come before the ones around them.
        for i in (first..self.groups.len()).rev() {
            let inner = &self.groups[i];
            let inside = |outer: &PaintGroup| {
                (0..3).all(|k| outer.from[k] <= inner.from[k] && inner.to[k] <= outer.to[k])
            };
            if !tops.iter().any(|&t| inside(&self.groups[t])) {
                tops.push(i);
            }
        }
        tops
    }

    /// What a view painted since `from`, groups taken for one item each
    /// and what they hold left out. A mask adds nothing to the view.
    fn group_items(&self, from: [usize; 3], held: &[Held], nested: &[usize]) -> Vec<Item> {
        let [q, i, t] = from;
        let quads = self.quads.iter().enumerate().skip(q);
        let images = self.images.iter().enumerate().skip(i);
        let texts = self.texts.iter().enumerate().skip(t);
        let quads = quads
            .filter(|(at, _)| !is_held(held, 0, *at))
            .filter_map(|(_, quad)| Some(Item::plain(quad.covers()?, quad.extent()?)));
        let images = images
            .filter(|(at, _)| !is_held(held, 1, *at))
            .map(|(_, image)| Item::plain(image.covers(), image.covers()));
        let texts = texts
            .filter(|(at, _)| !is_held(held, 2, *at))
            .map(|(_, text)| text_item(text));
        let groups = nested
            .iter()
            .filter(|&&g| !self.groups[g].mask)
            .map(|&g| Item::plain(self.groups[g].bounds, self.groups[g].bounds));
        quads
            .chain(images)
            .chain(texts)
            .chain(groups)
            .filter(|item| !rect_is_empty(item.extent))
            .collect()
    }

    /// Divide the opacity out of what a group holds, but for what its own
    /// groups hold, which is relative already.
    fn make_relative(&mut self, from: [usize; 3], held: &[Held], nested: &[usize], composed: f32) {
        let relative = |opacity: f32| (opacity / composed).min(1.0);
        for (at, quad) in self.quads.iter_mut().enumerate().skip(from[0]) {
            if !is_held(held, 0, at) {
                quad.opacity = relative(quad.opacity);
            }
        }
        for (at, image) in self.images.iter_mut().enumerate().skip(from[1]) {
            if !is_held(held, 1, at) {
                image.opacity = relative(image.opacity);
            }
        }
        for (at, text) in self.texts.iter_mut().enumerate().skip(from[2]) {
            if !is_held(held, 2, at) {
                text.opacity = relative(text.opacity);
            }
        }
        for &g in nested {
            self.groups[g].opacity = relative(self.groups[g].opacity);
        }
    }

    /// Make a layer begin at `at`, if none does yet. A group that starts the
    /// list gets an empty layer before it, which `layer_span` counts on.
    fn insert_layer_start(&mut self, at: [usize; 3]) {
        let k = self.layers.partition_point(|l| *l < at);
        if self.layers.get(k) != Some(&at) {
            self.layers.insert(k, at);
        }
    }

    /// The layers, as indices into `layer_ranges`, that make up a group.
    pub fn layer_span(&self, group: &PaintGroup) -> Range<usize> {
        let layer_at = |at: [usize; 3]| self.layers.partition_point(|l| *l < at) + 1;
        layer_at(group.from)..layer_at(group.to)
    }

    /// Whether a quad is part of a group.
    pub fn quad_in_group(&self, quad: usize) -> bool {
        self.groups
            .iter()
            .any(|group| (group.from[0]..group.to[0]).contains(&quad))
    }
}

/// Whether quads that a faded view emits on their own would overlap.
pub fn quads_need_group(quads: &[PaintQuad]) -> bool {
    let items: Vec<Item> = quads
        .iter()
        .filter_map(|quad| Some(Item::plain(quad.covers()?, quad.extent()?)))
        .collect();
    needs_group(&items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::color::Color;
    use crate::scene::{Clip, IDENTITY};

    fn item(rect: [f32; 4]) -> Item {
        Item::plain(rect, rect)
    }

    fn quad(rect: [f32; 4]) -> PaintQuad {
        PaintQuad::fill(rect, Color([1.0, 0.0, 0.0, 1.0]), Clip::NONE, IDENTITY)
    }

    #[test]
    fn nothing_or_one_thing_needs_no_group() {
        assert!(!needs_group(&[]));
        assert!(!needs_group(&[item([0.0, 0.0, 50.0, 50.0])]));
    }

    #[test]
    fn things_apart_need_no_group() {
        let apart = [item([0.0, 0.0, 10.0, 10.0]), item([20.0, 0.0, 10.0, 10.0])];
        assert!(!needs_group(&apart));
        // Touching along an edge is not overlapping.
        let touching = [item([0.0, 0.0, 10.0, 10.0]), item([10.0, 0.0, 10.0, 10.0])];
        assert!(!needs_group(&touching));
    }

    #[test]
    fn overlapping_things_need_a_group() {
        let over = [item([0.0, 0.0, 10.0, 10.0]), item([5.0, 5.0, 10.0, 10.0])];
        assert!(needs_group(&over));
        // A child over its parent's background.
        let child = [
            item([0.0, 0.0, 100.0, 100.0]),
            item([10.0, 10.0, 20.0, 20.0]),
        ];
        assert!(needs_group(&child));
    }

    #[test]
    fn a_thing_that_paints_over_itself_needs_a_group() {
        let shadowed = Item {
            layered: true,
            ..item([0.0, 0.0, 10.0, 10.0])
        };
        assert!(needs_group(&[shadowed]));
    }

    #[test]
    fn a_crowd_needs_a_group_without_being_compared() {
        let crowd: Vec<Item> = (0..=PAIRWISE_LIMIT)
            .map(|i| item([i as f32 * 20.0, 0.0, 10.0, 10.0]))
            .collect();
        assert!(needs_group(&crowd));
        assert!(!needs_group(&crowd[..PAIRWISE_LIMIT]));
    }

    #[test]
    fn a_quad_with_a_shadow_overlaps_its_own_box() {
        let mut shadow = quad([-9.0, -9.0, 68.0, 68.0]);
        shadow.shadow = crate::scene::Shadow {
            sigma: 3.0,
            reach: 9.0,
        };
        assert!(quads_need_group(&[shadow, quad([0.0, 0.0, 50.0, 50.0])]));
        assert!(!quads_need_group(&[quad([0.0, 0.0, 50.0, 50.0])]));
    }

    #[test]
    fn a_lone_overlapping_pair_becomes_a_group_around_its_layers() {
        let mut list = PaintList::default();
        list.quads.push(quad([0.0, 0.0, 10.0, 10.0]));
        let mark = list.begin_group();
        list.quads
            .push(quad([0.0, 0.0, 100.0, 100.0]).with_opacity(0.5));
        list.quads
            .push(quad([10.0, 10.0, 20.0, 20.0]).with_opacity(0.5));
        list.close_group(mark, 0.5);
        list.quads.push(quad([200.0, 0.0, 10.0, 10.0]));

        assert_eq!(list.groups.len(), 1);
        let group = &list.groups[0];
        assert_eq!((group.from, group.to), ([1, 0, 0], [3, 0, 0]));
        assert_eq!(group.opacity, 0.5);
        assert_eq!(group.bounds, [0.0, 0.0, 100.0, 100.0]);
        // The group's quads no longer carry the opacity.
        assert_eq!([list.quads[1].opacity, list.quads[2].opacity], [1.0, 1.0]);
        // Before, the group, after.
        assert_eq!(list.layer_span(group), 1..2);
        assert_eq!(
            list.layer_ranges(),
            vec![
                [(0, 1), (0, 0), (0, 0)],
                [(1, 3), (0, 0), (0, 0)],
                [(3, 4), (0, 0), (0, 0)]
            ]
        );
    }

    #[test]
    fn a_group_that_starts_the_list_leaves_the_first_layer_empty() {
        let mut list = PaintList::default();
        let mark = list.begin_group();
        list.quads.push(quad([0.0, 0.0, 10.0, 10.0]));
        list.quads.push(quad([5.0, 5.0, 10.0, 10.0]));
        list.close_group(mark, 0.5);
        assert_eq!(list.layer_span(&list.groups[0]), 1..2);
        assert_eq!(list.layer_ranges()[0], [(0, 0), (0, 0), (0, 0)]);
    }

    #[test]
    fn a_view_whose_children_are_apart_stays_folded() {
        let mut list = PaintList::default();
        let mark = list.begin_group();
        list.quads
            .push(quad([0.0, 0.0, 10.0, 10.0]).with_opacity(0.5));
        list.quads
            .push(quad([20.0, 0.0, 10.0, 10.0]).with_opacity(0.5));
        list.close_group(mark, 0.5);
        assert!(list.groups.is_empty());
        assert_eq!(list.quads[0].opacity, 0.5);
        assert!(list.layers.is_empty());
    }

    #[test]
    fn a_mask_covers_all_that_its_view_paints() {
        let mut list = PaintList::default();
        let view = list.begin_group();
        list.quads
            .push(quad([0.0, 0.0, 100.0, 100.0]).with_opacity(0.5));
        let mask = list.begin_group();
        list.quads
            .push(quad([10.0, 10.0, 20.0, 20.0]).with_opacity(0.5));
        list.close_mask(mask, 0.5);
        list.close_group(view, 0.5);

        let [mask, view] = &list.groups[..] else {
            panic!("the mask, then the view");
        };
        assert!(mask.mask && !view.mask);
        assert_eq!((mask.from, mask.to), ([1, 0, 0], [2, 0, 0]));
        assert_eq!((view.from, view.to), ([0, 0, 0], [2, 0, 0]));
        assert_eq!(mask.bounds, view.bounds);
        // Only the view is faded.
        assert_eq!([mask.opacity, view.opacity], [1.0, 0.5]);
        assert!(list.quads.iter().all(|quad| quad.opacity == 1.0));
    }

    #[test]
    fn a_mask_or_a_view_that_paints_nothing_is_still_a_group() {
        let mut list = PaintList::default();
        let view = list.begin_group();
        list.quads.push(quad([0.0, 0.0, 100.0, 100.0]));
        let mask = list.begin_group();
        list.close_mask(mask, 1.0);
        list.close_group(view, 1.0);
        assert_eq!(list.groups.len(), 2);
        assert!(list.layer_span(&list.groups[0]).is_empty());
        assert_eq!(list.groups[0].bounds, [0.0, 0.0, 100.0, 100.0]);

        let mut list = PaintList::default();
        let view = list.begin_group();
        let mask = list.begin_group();
        list.quads.push(quad([0.0, 0.0, 10.0, 10.0]));
        list.close_mask(mask, 1.0);
        list.close_group(view, 1.0);
        // Were the mask alone, it would cut the page.
        assert_eq!(list.groups.len(), 2);
    }

    #[test]
    fn a_group_inside_a_group_keeps_its_own_opacity() {
        let mut list = PaintList::default();
        let outer = list.begin_group();
        list.quads
            .push(quad([0.0, 0.0, 100.0, 100.0]).with_opacity(0.5));
        let inner = list.begin_group();
        list.quads
            .push(quad([10.0, 10.0, 50.0, 50.0]).with_opacity(0.25));
        list.quads
            .push(quad([20.0, 20.0, 10.0, 10.0]).with_opacity(0.25));
        list.close_group(inner, 0.25);
        list.close_group(outer, 0.5);

        assert_eq!(list.groups.len(), 2);
        // The inner group is half as strong as the outer around it, and
        // what it holds is not touched by either.
        assert_eq!(list.groups[0].opacity, 0.5);
        assert_eq!(list.groups[1].opacity, 0.5);
        assert_eq!(list.quads[0].opacity, 1.0);
        assert_eq!([list.quads[1].opacity, list.quads[2].opacity], [1.0, 1.0]);
        let outer_span = list.layer_span(&list.groups[1]);
        let inner_span = list.layer_span(&list.groups[0]);
        assert!(outer_span.start <= inner_span.start && inner_span.end <= outer_span.end);
        assert!(list.quad_in_group(0) && list.quad_in_group(2));
    }
}
