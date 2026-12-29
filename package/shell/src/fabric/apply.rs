//! Applying the mounting mutation stream to the retained arena: create,
//! update, insert, remove and delete of nodes, keeping parent and child
//! links consistent (an insert that would form a cycle is dropped) and
//! recording what each mutation dirtied for the next frame.

use std::collections::HashSet;

use super::wire::RnGpuMutation;
use super::{
    argb_to_color, FNode, FabricState, HostEvent, ImageRef, MutWidget, Mutation, MutationKind,
    WebViewRef,
};
use crate::input::InputState;
use crate::paint::color::Color;
use crate::scene::{Border, ImageSource};
use crate::text::{TextRun, TextStyle};

impl FabricState {
    pub(super) fn apply(&mut self, m: &RnGpuMutation) {
        match Mutation::from_ffi(m) {
            Some(owned) => self.apply_owned(&owned),
            None => log::warn!("ignoring a mutation of an unknown kind"),
        }
    }

    /// Apply one mutation to the retained arena (from the C++ mounting
    /// callbacks).
    pub fn apply_owned(&mut self, m: &Mutation) {
        match m.kind {
            MutationKind::Create | MutationKind::Update => self.upsert(m),
            MutationKind::Delete => {
                self.touch_svg(m.tag);
                // The node leaves the arena and its parent's child list.
                // Its own children are deleted by their mutations.
                self.pending_complex = true;
                self.detach_from_parent(m.tag);
                if self.focused == Some(m.tag) {
                    self.focused = None;
                }
                if let Some(block) = self.nodes.remove(&m.tag).and_then(|n| n.text) {
                    self.cache.put_block(block);
                }
            }
            MutationKind::Insert => {
                // Attach `tag` under `parent` at `index`. A node has one
                // parent, so a child already attached elsewhere (a move)
                // is detached first. Attaching a node under itself or one
                // of its descendants would make a cycle the flatten walk
                // never leaves, so that mutation is dropped.
                if self.is_within(m.tag, m.parent) {
                    log::warn!(
                        "dropping insert of node {} under node {}: it would form a cycle",
                        m.tag,
                        m.parent
                    );
                    return;
                }
                self.pending_complex = true;
                self.touch_svg(m.tag);
                self.detach_from_parent(m.tag);
                let parent = self.nodes.entry(m.parent).or_insert_with(FNode::empty);
                let idx = (m.index.max(0) as usize).min(parent.children.len());
                parent.children.insert(idx, m.tag);
                self.nodes.entry(m.tag).or_insert_with(FNode::empty).parent = m.parent;
                self.invalidate_subtree(m.parent);
            }
            MutationKind::Remove => {
                // Detach `tag` from `parent`; the node itself stays until
                // its own Delete arrives.
                self.touch_svg(m.tag);
                self.pending_complex = true;
                if let Some(parent) = self.nodes.get_mut(&m.parent) {
                    parent.children.retain(|&t| t != m.tag);
                }
                if let Some(child) = self.nodes.get_mut(&m.tag) {
                    if child.parent == m.parent {
                        child.parent = 0;
                    }
                }
                self.invalidate_subtree(m.parent);
            }
        }
        self.dirty = true;
        self.layout_dirty = true;
    }

    /// Create a node, or replace an existing node's props. What the host
    /// owns (scroll offset, caret, selection) survives an update.
    fn upsert(&mut self, m: &Mutation) {
        let patchable = m.kind == MutationKind::Update
            && self.nodes.get(&m.tag).is_some_and(|n| can_patch(n, m));
        if patchable {
            self.pending_updates.push(m.tag);
        } else {
            self.pending_complex = true;
        }
        if m.kind == MutationKind::Create && m.input.as_ref().is_some_and(|i| i.auto_focus) {
            self.host_events.push(HostEvent::Focus(m.tag));
        }
        let entry = self.nodes.entry(m.tag).or_insert_with(FNode::empty);
        entry.frame = m.frame;
        entry.content_insets = m.content_insets;
        entry.bg = argb_to_color(m.bg);
        entry.border = Border {
            widths: m.border_widths,
            colors: m
                .border_colors
                .map(|argb| argb_to_color(argb).unwrap_or(Color::TRANSPARENT)),
            style: m.border_style,
        };
        entry.radii = m.radii;
        entry.opacity = m.opacity;
        // The image of an SVG drawing is written from its elements.
        self.svg_dirty |= m.svg.is_some();
        entry.svg.clone_from(&m.svg);
        if m.svg.is_none() {
            entry.img = m.image.as_ref().map(|i| ImageRef {
                source: shared_source(entry.img.as_ref().map(|old| &old.source), &i.source),
                resize_mode: i.resize_mode,
                tint: i.tint,
            });
        }
        entry.webview = m.webview.as_ref().map(|w| WebViewRef {
            uri: shared_uri(entry.webview.as_ref().map(|old| &old.uri), &w.uri),
        });
        entry.gpu = m.gpu.clone();
        entry.clips = m.clips;
        entry.pointer_events = m.pointer_events;
        entry.a11y = m.a11y.clone();
        entry.cursor = m.cursor;
        entry.transform = m.transform;
        entry.transform_origin = m.transform_origin;
        entry.shadow = m.shadow;
        entry.outline = m.outline;
        entry.widget = m.widget;
        entry.gradients = m.gradients.clone();
        entry.selectable = m.text.as_ref().is_some_and(|t| t.selectable);
        entry.scroll = m.is_scroll.then(|| entry.scroll.unwrap_or([0.0, 0.0]));
        // Only a new value scrolls: the user may have scrolled since.
        if entry.content_offset != m.content_offset {
            entry.content_offset = m.content_offset;
            entry.content_offset_due = true;
        }
        entry.input = m
            .input
            .as_ref()
            .map(|props| InputState::from_props(props, m.text.as_ref(), entry.input.take()));

        if entry.input.is_some() {
            self.shape_input(m.tag);
        } else if let Some(t) = &m.text {
            let style = TextStyle {
                font_size: t.size,
                weight: t.weight,
                line_height: (t.line_height > 0.0).then_some(t.line_height),
                color: argb_to_color(t.argb).unwrap_or(Color([0.0, 0.0, 0.0, 1.0])),
                paragraph: t.paragraph,
                fit: t.fit,
            };
            let [left, top, right, bottom] = m.content_insets;
            let room = [m.frame[2] - left - right, m.frame[3] - top - bottom];
            let fonts = self.fonts();
            let (style, runs) =
                self.cache
                    .fit(&mut fonts.borrow_mut(), &t.content, style, &t.runs, room);
            self.check_text_selection(m.tag, &t.content, t.selectable);
            self.shape_text(m.tag, &t.content, style, &runs);
        } else if let Some(old) = entry.text.take() {
            self.cache.put_block(old);
        }
        self.invalidate_subtree(m.tag);
    }

    /// Invariant: FabricHost::start installs the font system before the
    /// first mutation (tests install one too).
    fn fonts(&self) -> std::rc::Rc<std::cell::RefCell<cosmic_text::FontSystem>> {
        self.font_system
            .clone()
            .expect("font_system is installed before any mutation is applied")
    }

    /// A font the app loaded while it runs, as the family `name`.
    pub(crate) fn add_font(&mut self, name: &str, file: Vec<u8>) -> Result<(), String> {
        let fonts = self.font_system.clone().ok_or("no text engine")?;
        let mut fonts = fonts.borrow_mut();
        self.cache.add_font(&mut fonts, name, file)
    }

    /// Give a node the shaped block for `content`, keeping the one it has
    /// when nothing that affects shaping changed.
    pub(crate) fn shape_text(
        &mut self,
        tag: i32,
        content: &str,
        style: TextStyle,
        runs: &[TextRun],
    ) {
        let fonts = self.fonts();
        let Some(node) = self.nodes.get_mut(&tag) else {
            return;
        };
        if let Some(block) = &mut node.text {
            if block.restyle(content, &style, runs) {
                self.invalidate_subtree(tag);
                return;
            }
        }
        if let Some(old) = node.text.take() {
            self.cache.put_block(old);
        }
        let block = self
            .cache
            .make_block(&mut fonts.borrow_mut(), content, style, runs);
        node.text = Some(block);
        self.invalidate_subtree(tag);
    }

    /// Have the SVG drawings written again if the node is part of one.
    fn touch_svg(&mut self, tag: i32) {
        self.svg_dirty |= self.nodes.get(&tag).is_some_and(|n| n.svg.is_some());
    }

    /// Remove `tag` from the child list of the parent recorded on it.
    fn detach_from_parent(&mut self, tag: i32) {
        let Some(parent) = self.nodes.get(&tag).map(|n| n.parent) else {
            return;
        };
        if let Some(p) = self.nodes.get_mut(&parent) {
            p.children.retain(|&c| c != tag);
        }
        self.invalidate_subtree(parent);
    }

    /// Whether `tag` is `root` or lies somewhere below it in the arena.
    fn is_within(&self, root: i32, tag: i32) -> bool {
        let mut stack = vec![root];
        let mut seen = HashSet::new();
        while let Some(t) = stack.pop() {
            if t == tag {
                return true;
            }
            if !seen.insert(t) {
                continue;
            }
            if let Some(node) = self.nodes.get(&t) {
                stack.extend(node.children.iter().copied());
            }
        }
        false
    }
}

/// Whether an update can be patched into the flat cache in place: a
/// childless node that only paints quads, whose place in the tree and
/// hit-test behaviour the update leaves alone.
fn can_patch(n: &FNode, m: &Mutation) -> bool {
    let plain_node = n.text.is_none()
        && n.img.is_none()
        && n.input.is_none()
        && n.webview.is_none()
        && n.gpu.is_none()
        && n.svg.is_none()
        && n.children.is_empty();
    let plain_update = m.text.is_none()
        && m.image.is_none()
        && m.input.is_none()
        && m.webview.is_none()
        && m.gpu.is_none();
    plain_node
        && plain_update
        && n.transform == m.transform
        && n.transform_origin == m.transform_origin
        && n.shadow == m.shadow
        && n.outline == m.outline
        && n.pointer_events == m.pointer_events
        && n.a11y == m.a11y
        && n.scroll.is_some() == m.is_scroll
        && widget_state(n.widget) == widget_state(m.widget)
}

/// What a widget does beyond painting: whether a switch takes presses, and
/// whether a spinner keeps the frame loop ticking.
fn widget_state(widget: Option<MutWidget>) -> Option<bool> {
    match widget {
        Some(MutWidget::Switch { disabled, .. }) => Some(disabled),
        Some(MutWidget::Spinner { animating, .. }) => Some(animating),
        _ => None,
    }
}

/// The URI as a shared string, reusing the old one when it is unchanged.
fn shared_uri(old: Option<&std::sync::Arc<str>>, uri: &str) -> std::sync::Arc<str> {
    match old {
        Some(old) if **old == *uri => old.clone(),
        _ => std::sync::Arc::from(uri),
    }
}

/// The image source as a shared value, reusing the old one when unchanged.
pub(super) fn shared_source(
    old: Option<&std::sync::Arc<ImageSource>>,
    source: &ImageSource,
) -> std::sync::Arc<ImageSource> {
    match old {
        Some(old) if **old == *source => old.clone(),
        _ => std::sync::Arc::new(source.clone()),
    }
}
