//! ScrollView state: wheel and smooth scrolling, scrollTo, the content
//! metrics the flatten and the host read, and keyboard scroll targeting.
//! The scrollbar's show time (SCROLLBAR_SHOW) stays in `fabric`.

use crate::fabric::{FabricState, HostEvent, SCROLLBAR_SHOW};

/// A ScrollView moved: React Native's onScroll, in logical px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScrollEvent {
    pub(crate) tag: i32,
    pub(crate) offset: [f32; 2],
    /// The size of what is scrolled, and of the ScrollView.
    pub(crate) content: [f32; 2],
    pub(crate) viewport: [f32; 2],
    /// The last of a smooth scroll.
    pub(crate) settled: bool,
}

impl FabricState {
    /// Scroll a ScrollView by a wheel delta (logical px), clamped to
    /// its content extent. Returns the event when the offset changed.
    pub(crate) fn scroll_by(&mut self, tag: i32, dx: f32, dy: f32) -> Option<ScrollEvent> {
        // Content extent: the union of the children's frames (the
        // ScrollView's single content container in practice).
        let (content, viewport) = self.scroll_metrics(tag)?;
        let max = [
            (content[0] - viewport[0]).max(0.0),
            (content[1] - viewport[1]).max(0.0),
        ];
        let node = self.nodes.get_mut(&tag)?;
        let old = node.scroll?;
        let new = [
            (old[0] + dx).clamp(0.0, max[0]),
            (old[1] + dy).clamp(0.0, max[1]),
        ];
        if new == old {
            return None;
        }
        let clips = node.clips;
        node.scroll = Some(new);
        node.scroll_active_at = Some(std::time::Instant::now());
        if !clips {
            self.invalidate_subtree(tag);
        }
        self.pending_complex = true;
        self.dirty = true;
        self.layout_dirty = true;
        Some(ScrollEvent {
            tag,
            offset: new,
            content,
            viewport,
            settled: false,
        })
    }

    /// Content extent (children union) and viewport of a ScrollView.
    pub fn scroll_metrics(&self, tag: i32) -> Option<([f32; 2], [f32; 2])> {
        let node = self.nodes.get(&tag)?;
        node.scroll?;
        let mut cw = 0.0f32;
        let mut ch = 0.0f32;
        for child in &node.children {
            if let Some(c) = self.nodes.get(child) {
                cw = cw.max(c.frame[0] + c.frame[2]);
                ch = ch.max(c.frame[1] + c.frame[3]);
            }
        }
        Some(([cw, ch], [node.frame[2], node.frame[3]]))
    }

    /// Smooth scroll by a delta: the target advances (from the current
    /// target when one is pending, so rapid ticks accumulate) and
    /// `step_scrolls` eases toward it. Clamped to the content.
    pub fn scroll_smooth_by(&mut self, tag: i32, dx: f32, dy: f32) {
        let Some((content, viewport)) = self.scroll_metrics(tag) else {
            return;
        };
        let Some(node) = self.nodes.get_mut(&tag) else {
            return;
        };
        let Some(offset) = node.scroll else {
            return;
        };
        let base = node.scroll_target.unwrap_or(offset);
        let target = [
            (base[0] + dx).clamp(0.0, (content[0] - viewport[0]).max(0.0)),
            (base[1] + dy).clamp(0.0, (content[1] - viewport[1]).max(0.0)),
        ];
        if target == offset {
            node.scroll_target = None;
            return;
        }
        node.scroll_target = Some(target);
        node.scroll_active_at = Some(std::time::Instant::now());
        self.dirty = true;
        self.layout_dirty = true;
    }

    /// RN's scrollTo command: jump or ease to an absolute offset. A jump
    /// queues its onScroll, since JS is still inside the command call.
    pub fn scroll_to(&mut self, tag: i32, x: f32, y: f32, animated: bool) {
        let Some(node) = self.nodes.get_mut(&tag) else {
            return;
        };
        let Some(offset) = node.scroll else {
            return;
        };
        // The new target replaces one still being eased to.
        node.scroll_target = None;
        let (dx, dy) = (x - offset[0], y - offset[1]);
        if animated {
            self.scroll_smooth_by(tag, dx, dy);
        } else if let Some(event) = self.scroll_by(tag, dx, dy) {
            self.host_events.push(HostEvent::Scrolled(event));
        }
    }

    /// Any smooth scroll in flight, or a scrollbar still fading: the
    /// runners keep display frames coming while this holds.
    pub fn scroll_animating(&self) -> bool {
        let now = std::time::Instant::now();
        self.nodes.values().any(|n| {
            n.scroll_target.is_some()
                || n.scroll_active_at
                    .map(|t| now.duration_since(t) < SCROLLBAR_SHOW)
                    .unwrap_or(false)
        })
    }

    /// Advance smooth scrolls one display frame (exponential ease, a
    /// few frames to settle). Returns the onScroll metrics for every
    /// ScrollView that moved.
    pub(crate) fn step_scrolls(&mut self) -> Vec<ScrollEvent> {
        self.clamp_scrolls();
        self.scroll_to_props();
        let tags: Vec<i32> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.scroll_target.is_some())
            .map(|(t, _)| *t)
            .collect();
        let mut events = Vec::new();
        for tag in tags {
            let Some(node) = self.nodes.get(&tag) else {
                continue;
            };
            let (Some(offset), Some(target)) = (node.scroll, node.scroll_target) else {
                continue;
            };
            let d = [target[0] - offset[0], target[1] - offset[1]];
            let (dx, dy) = if d[0].abs() < 0.5 && d[1].abs() < 0.5 {
                (d[0], d[1])
            } else {
                (d[0] * 0.3, d[1] * 0.3)
            };
            let done = (d[0] - dx).abs() < 0.5 && (d[1] - dy).abs() < 0.5;
            let moved = self.scroll_by(tag, dx, dy);
            // Content that shrank can put the target out of reach.
            let done = done || moved.is_none();
            if let Some(event) = moved {
                events.push(ScrollEvent {
                    settled: done,
                    ..event
                });
            }
            if done {
                if let Some(n) = self.nodes.get_mut(&tag) {
                    n.scroll_target = None;
                }
            }
        }
        // A fading scrollbar repaints its ScrollView each frame.
        let now = std::time::Instant::now();
        let on_screen = |tag| {
            self.flat
                .as_ref()
                .is_some_and(|f| f.node_ctx.contains_key(tag))
        };
        let fading = self.nodes.iter().any(|(tag, n)| {
            n.scroll_target.is_none()
                && n.scroll_active_at
                    .is_some_and(|t| now.duration_since(t) < SCROLLBAR_SHOW)
                && on_screen(tag)
        });
        if fading {
            self.pending_complex = true;
            self.dirty = true;
            self.layout_dirty = true;
        }
        events
    }

    /// Scroll to each new `contentOffset`, now that the content is in place.
    fn scroll_to_props(&mut self) {
        if !self.layout_dirty {
            return;
        }
        let due = self.nodes.iter_mut().filter(|(_, n)| n.content_offset_due);
        let due: Vec<_> = due
            .map(|(tag, n)| {
                n.content_offset_due = false;
                (*tag, n.content_offset)
            })
            .collect();
        for (tag, [x, y]) in due {
            self.scroll_to(tag, x, y, false);
        }
    }

    /// After a layout change, bring offsets past the end of shrunken
    /// content back in range.
    fn clamp_scrolls(&mut self) {
        if !self.layout_dirty {
            return;
        }
        let scrolled: Vec<i32> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.scroll.is_some_and(|offset| offset != [0.0, 0.0]))
            .map(|(tag, _)| *tag)
            .collect();
        for tag in scrolled {
            if let Some(event) = self.scroll_by(tag, 0.0, 0.0) {
                self.host_events.push(HostEvent::Scrolled(event));
            }
        }
    }

    /// The ScrollView keyboard scrolling should act on for a focused
    /// tag: the tag itself when it scrolls, else its nearest scrolling
    /// ancestor.
    pub fn scroll_container(&self, tag: i32) -> Option<i32> {
        let mut cur = tag;
        for _ in 0..256 {
            let node = self.nodes.get(&cur)?;
            if node.scroll.is_some() {
                return Some(cur);
            }
            if node.parent == 0 || node.parent == cur {
                return None;
            }
            cur = node.parent;
        }
        None
    }
}
