//! Paint-list production from the retained arena: the full flatten walk,
//! the leaf-only in-place patch that keeps steady-state animation off
//! the full path, and the quad emission both share so they can never
//! drift.

use crate::paint::color::Color;

use crate::scene::{
    affine_about, affine_bounds, affine_mul, intersect_rect, quads_need_group, rect_is_empty,
    Border, Clip, HitRect, ImageSource, PaintImage, PaintQuad, PaintText, PaintWebView, Shadow,
    IDENTITY,
};

use super::paint::union_rect;

use crate::fabric::{
    argb_to_color, FNode, FabricState, FlatCache, MutGradient, MutWidget, PointerEvents,
    SubtreeBounds, ROOT_TAG,
};

use crate::input::InputView;

use super::gradient::GradientRef;
use super::widgets::{
    emit_focus_ring, emit_input_caret, emit_selection, emit_widget, switch_enabled,
};

/// What a node inherits from its ancestors while it is flattened.
#[derive(Clone, Copy)]
struct Inherited {
    /// Absolute origin the node's frame is relative to (a ScrollView's
    /// children are shifted by its offset).
    origin: [f32; 2],
    opacity: f32,
    clip: Clip,
    /// Visible region in surface coordinates (surface intersected with
    /// ancestor clips), used to skip subtrees that paint outside it.
    cull: [f32; 4],
    /// Composed affine of the ancestors.
    xf: [f32; 6],
    /// An ancestor is accessibility-hidden: the subtree leaves traversal.
    a11y_hidden: bool,
    /// An ancestor's `pointerEvents` keeps the pointer off the subtree.
    pointer_blocked: bool,
}

impl Inherited {
    /// What the root's children inherit: the surface origin, full
    /// opacity, no clip, no transform.
    fn root(surface: Option<[f32; 4]>) -> Self {
        Inherited {
            origin: [0.0, 0.0],
            opacity: 1.0,
            clip: Clip::NONE,
            cull: surface.unwrap_or(Clip::NONE.rect),
            xf: IDENTITY,
            a11y_hidden: false,
            pointer_blocked: false,
        }
    }
}

/// A node's resolved placement for one flatten pass: the box, the
/// composed opacity, clip, and transform every quad, image, and text of
/// the node is emitted with.
#[derive(Clone, Copy)]
pub(super) struct Placed {
    pub(super) tag: i32,
    /// Absolute box: x, y, width, height.
    pub(super) rect: [f32; 4],
    /// Opacity composed from the ancestors and the node.
    pub(super) opacity: f32,
    pub(super) clip: Clip,
    /// Composed affine of the node and its ancestors.
    pub(super) xf: [f32; 6],
    pub(super) radii: [f32; 4],
}

/// The node fields one flatten pass reads, copied out of the arena so
/// the borrow ends before the subtree is walked.
struct NodeSnapshot {
    frame: [f32; 4],
    content_insets: [f32; 4],
    bg: Option<Color>,
    border: Border,
    radii: [f32; 4],
    opacity: f32,
    children: Vec<i32>,
    has_text: bool,
    img: Option<crate::fabric::ImageRef>,
    is_svg: bool,
    input: Option<crate::fabric::InputState>,
    webview: Option<crate::fabric::WebViewRef>,
    gpu: Option<crate::fabric::mutation::MutGpuViewport>,
    clips: bool,
    pointer_events: PointerEvents,
    scroll: Option<[f32; 2]>,
    a11y: Option<crate::fabric::mutation::MutA11y>,
    transform: Option<[f32; 6]>,
    shadow: Option<crate::fabric::mutation::MutShadow>,
    outline: Option<crate::fabric::MutOutline>,
    widget: Option<crate::fabric::MutWidget>,
    gradients: Vec<MutGradient>,
}

impl NodeSnapshot {
    fn of(n: &FNode) -> Self {
        NodeSnapshot {
            frame: n.frame,
            content_insets: n.content_insets,
            bg: n.bg,
            border: n.border,
            radii: n.radii,
            opacity: n.opacity,
            // An SVG drawing is one image, elements and all.
            children: match n.svg {
                Some(_) => Vec::new(),
                None => n.children.clone(),
            },
            has_text: n.text.is_some(),
            img: n.img.clone(),
            is_svg: n.svg.is_some(),
            input: n.input.clone(),
            webview: n.webview.clone(),
            gpu: n.gpu.clone(),
            clips: n.clips,
            pointer_events: n.pointer_events,
            scroll: n.scroll,
            a11y: n.a11y.clone(),
            transform: n.transform,
            shadow: n.shadow,
            outline: n.outline,
            widget: n.widget,
            gradients: n.gradients.clone(),
        }
    }
}

impl FabricState {
    pub(crate) fn rebuild_flat(&mut self) {
        if std::mem::take(&mut self.svg_dirty) {
            self.draw_svgs();
        }
        let mut flat = FlatCache::default();
        let (root_children, surface) = self
            .nodes
            .get(&ROOT_TAG)
            .map(|n| {
                let rect = [0.0, 0.0, n.frame[2], n.frame[3]];
                (n.children.clone(), (!rect_is_empty(rect)).then_some(rect))
            })
            .unwrap_or_default();
        let mut keep_path = Vec::new();
        if let Some(tag) = self.focused {
            keep_path.extend(self.ancestor_chain(tag));
        }
        if let Some(selection) = self.text_selection {
            keep_path.extend(self.ancestor_chain(selection.tag()));
        }
        self.set_spinners_animating(false);
        for child in root_children {
            self.flatten_node(child, Inherited::root(surface), &keep_path, &mut flat);
        }
        // Modal layers: each ModalHostView subtree paints above the
        // whole tree, at the surface origin, unclipped, in mount order
        // (the platforms present modals as separate windows; here they
        // are the top layers of the same surface).
        let mut layers = std::mem::take(&mut flat.modal_layers);
        while !layers.is_empty() {
            for tag in layers.drain(..) {
                flat.paint.push_layer();
                let children = self
                    .nodes
                    .get(&tag)
                    .map(|n| n.children.clone())
                    .unwrap_or_default();
                let opacity = self.nodes.get(&tag).map(|n| n.opacity).unwrap_or(1.0);
                self.flatten_modal_frame(tag, &mut flat);
                for child in children {
                    let inherited = Inherited {
                        opacity,
                        ..Inherited::root(surface)
                    };
                    self.flatten_node(child, inherited, &keep_path, &mut flat);
                }
            }
            // Modals opened from within modals.
            layers = std::mem::take(&mut flat.modal_layers);
        }
        self.flat = Some(flat);
        self.layout_dirty = false;
    }

    /// The modal host's own box: a hit rect covering the surface (so
    /// pointer events cannot fall through to the page below) and, for
    /// an opaque modal, nothing else (RN's Modal paints its own white
    /// container child; a transparent modal shows the page through).
    fn flatten_modal_frame(&mut self, tag: i32, flat: &mut FlatCache) {
        let root = self
            .nodes
            .get(&ROOT_TAG)
            .map(|n| n.frame)
            .unwrap_or([0.0, 0.0, 0.0, 0.0]);
        flat.node_ctx.insert(tag, ([0.0, 0.0], 1.0, Clip::NONE));
        flat.node_xf.insert(tag, IDENTITY);
        flat.paint.hits.push(HitRect {
            id: tag as u64,
            rect: [0.0, 0.0, root[2], root[3]],
            input: false,
            webview: false,
            scroll: false,
            focusable: false,
            pointer: true,
            modal: true,
            widget: 0,
        });
    }

    /// Cached paint bounds and walk-required flag for `tag`, computing and
    /// storing them (and any dirty descendants') lazily.
    fn subtree_bounds(&mut self, tag: i32) -> SubtreeBounds {
        if let Some(cached) = self.nodes.get(&tag).and_then(|n| n.subtree) {
            return cached;
        }
        let Some(node) = self.nodes.get(&tag) else {
            return SubtreeBounds {
                rect: None,
                keep_walking: false,
            };
        };
        // A modal host paints as a separate top-level layer, not inside its
        // parent's bounds, and must always be found during the walk.
        if matches!(node.widget, Some(MutWidget::Modal { .. })) {
            let result = SubtreeBounds {
                rect: None,
                keep_walking: true,
            };
            if let Some(node) = self.nodes.get_mut(&tag) {
                node.subtree = Some(result);
            }
            return result;
        }
        let frame = node.frame;
        let clips = node.clips;
        let scroll = node.scroll.unwrap_or([0.0, 0.0]);
        let transform = node.transform;
        let mut rect = own_paint_bounds(node);
        let mut keep_walking = is_keep_walking(node);
        let children = if node.svg.is_some() {
            Vec::new()
        } else {
            node.children.clone()
        };

        let mut child_rect: Option<[f32; 4]> = None;
        for child in children {
            let child_bounds = self.subtree_bounds(child);
            keep_walking |= child_bounds.keep_walking;
            if !clips {
                if let Some(mut r) = child_bounds.rect {
                    r[0] += frame[0] - scroll[0];
                    r[1] += frame[1] - scroll[1];
                    child_rect = union_opt(child_rect, Some(r));
                }
            }
        }
        rect = union_opt(rect, child_rect);
        if let (Some(r), Some(m)) = (rect, transform) {
            let center = [frame[0] + frame[2] / 2.0, frame[1] + frame[3] / 2.0];
            let bounds = affine_bounds(affine_about(m, center), r);
            rect = (!rect_is_empty(bounds)).then_some(bounds);
        }
        let result = SubtreeBounds { rect, keep_walking };
        if let Some(node) = self.nodes.get_mut(&tag) {
            node.subtree = Some(result);
        }
        result
    }

    fn flatten_node(
        &mut self,
        tag: i32,
        inherited: Inherited,
        keep_path: &[i32],
        flat: &mut FlatCache,
    ) {
        let Inherited {
            origin,
            opacity,
            clip,
            cull,
            xf: parent_xf,
            a11y_hidden,
            pointer_blocked,
        } = inherited;
        let bounds = self.subtree_bounds(tag);
        if !bounds.keep_walking && !keep_path.contains(&tag) {
            let visible = bounds.rect.is_some_and(|mut r| {
                r[0] += origin[0];
                r[1] += origin[1];
                !rect_is_empty(intersect_rect(affine_bounds(parent_xf, r), cull))
            });
            if !visible {
                return;
            }
        }
        let Some(node) = self.nodes.get(&tag).map(NodeSnapshot::of) else {
            return;
        };
        // A modal host is a layer, not a box in flow: defer its subtree
        // (see rebuild_flat) and paint nothing here.
        if matches!(node.widget, Some(crate::fabric::MutWidget::Modal { .. })) {
            flat.modal_layers.push(tag);
            return;
        }
        // Accessibility-hidden subtrees stay pointer-hittable (RN hides
        // them from assistive tech, not from touch) but leave keyboard
        // traversal, which is the assistive path here.
        let hidden = a11y_hidden || node.a11y.as_ref().map(|a| a.hidden).unwrap_or(false);
        let focusable = is_focusable(&node, hidden);
        flat.node_ctx.insert(tag, (origin, opacity, clip));
        let x = origin[0] + node.frame[0];
        let y = origin[1] + node.frame[1];
        let (w, h) = (node.frame[2], node.frame[3]);
        let opacity = opacity * node.opacity;
        // Transforms compose down the tree: this node's, about its own
        // center in untransformed coordinates, under the parent's.
        let xf = match node.transform {
            Some(m) => affine_mul(parent_xf, affine_about(m, [x + w / 2.0, y + h / 2.0])),
            None => parent_xf,
        };
        flat.node_xf.insert(tag, xf);
        let p = Placed {
            tag,
            rect: [x, y, w, h],
            opacity,
            clip,
            xf,
            radii: node.radii,
        };

        let pointer = !pointer_blocked
            && !matches!(
                node.pointer_events,
                PointerEvents::None | PointerEvents::BoxNone
            );
        emit_hit(&p, &node, focusable, pointer, flat);
        // A faded view and its children fade as one: see `close_group`. So
        // does a masked view, whose first child is the mask of the others.
        let mask = matches!(node.widget, Some(crate::fabric::MutWidget::Masked))
            .then(|| node.children.first().copied())
            .flatten()
            .filter(|_| opacity > 0.0);
        let faded = node.opacity < 1.0 && opacity > 0.0;
        let group = (faded || mask.is_some()).then(|| flat.paint.begin_group());
        let mut start = flat.paint.end();
        flat.node_start.insert(tag, start);
        if let Some(sh) = node.shadow {
            emit_shadow(&p, sh, &mut flat.paint.quads, &mut flat.quad_tags);
        }
        let gradient = if node.gradients.is_empty() {
            GradientRef::NONE
        } else {
            flat.paint.add_gradients(&node.gradients, [w, h])
        };
        emit_quads(
            &p,
            node.bg,
            node.border,
            gradient,
            &mut flat.paint.quads,
            &mut flat.quad_tags,
        );
        if let Some(wg) = node.widget {
            self.paint_widget(&p, wg, flat);
        }
        if let Some(img) = node.img {
            // Only an <Image> hears about its source.
            let listener = (!node.is_svg).then_some(tag);
            emit_image(&p, img, listener, flat);
        }
        if let Some(gpu) = node.gpu {
            flat.paint.finish_node(start);
            emit_gpu_viewport(&p, gpu, flat);
            start = flat.paint.end();
        }
        if let Some(wv) = node.webview {
            emit_webview(&p, wv, flat);
        }
        if node.has_text {
            let mut content = content_box(&p, node.content_insets);
            let mut view = InputView::default();
            if node.input.is_some() {
                view = self.view_input(tag, [content[2], content[3]]);
                content[1] += view.top;
                content[3] -= view.top;
            }
            self.emit_decorations(&p, content, view.scroll, flat);
            if node.input.is_none() {
                let selected = self.selection_rects(tag).into_iter();
                let [left, top, ..] = content;
                let selected = selected.map(|[x, y, w, h]| [left + x, top + y, w, h]);
                emit_selection(&p, selected, flat);
            }
            let shadow_reach = self
                .nodes
                .get(&tag)
                .and_then(|n| n.text.as_ref())
                .and_then(|block| block.shadow_reach());
            emit_text(&p, content, view.scroll, shadow_reach, flat);
            if let (Some(input), Some(caret)) = (&node.input, view.caret) {
                emit_input_caret(&p, content, view.scroll, caret, input.argb, flat);
            }
        }
        // Keyboard focus ring: an outline quad on the focused node, so
        // traversal is visible without a pointer. Drawn for every kind
        // of focused node (inputs also show their caret); the color is
        // the platform accent until themes exist.
        if self.focused == Some(tag) && focusable {
            emit_focus_ring(&p, flat);
        }
        flat.paint.finish_node(start);

        // Children inherit the intersected clip when this node clips,
        // and shift by the scroll offset when it scrolls.
        let (child_clip, child_cull) = if node.clips {
            let (rect, radius) = padding_box(&p, node.border.widths);
            let child_clip = flat.paint.clip_to(clip, rect, radius, xf);
            (child_clip, intersect_rect(cull, child_clip.rect))
        } else {
            (clip, cull)
        };
        let child_origin = match node.scroll {
            Some(offset) => [x - offset[0], y - offset[1]],
            None => [x, y],
        };
        let inherited = Inherited {
            origin: child_origin,
            opacity: p.opacity,
            clip: child_clip,
            cull: child_cull,
            xf,
            a11y_hidden: hidden,
            pointer_blocked: pointer_blocked
                || matches!(
                    node.pointer_events,
                    PointerEvents::None | PointerEvents::BoxOnly
                ),
        };
        for &child in node.children.iter().skip(usize::from(mask.is_some())) {
            self.flatten_node(child, inherited, keep_path, flat);
        }
        if let Some(offset) = node.scroll {
            let start = flat.paint.end();
            self.emit_scrollbars(&p, offset, flat);
            flat.paint.finish_node(start);
        }
        if let Some(outline) = node.outline {
            let start = flat.paint.end();
            emit_outline(&p, outline, flat);
            flat.paint.finish_node(start);
        }
        if let Some(mask) = mask {
            let mark = flat.paint.begin_group();
            self.flatten_node(mask, inherited, keep_path, flat);
            flat.paint.close_mask(mark, opacity);
        }
        if let Some(mark) = group {
            flat.paint.close_group(mark, opacity);
        }
    }

    /// A text's span backgrounds, underlines and strikes, as quads under
    /// its glyphs.
    fn emit_decorations(
        &mut self,
        p: &Placed,
        content: [f32; 4],
        scroll: [f32; 2],
        flat: &mut FlatCache,
    ) {
        let block = self.nodes.get_mut(&p.tag).and_then(|n| n.text.as_mut());
        let (Some(block), Some(fonts)) =
            (block.filter(|b| b.is_decorated()), self.font_system.clone())
        else {
            return;
        };
        for line in block.decorations(&mut fonts.borrow_mut(), content[2]) {
            let mut rect = line.rect;
            rect[0] += content[0] - scroll[0];
            rect[1] += content[1] - scroll[1];
            // Only a field moves its text, and then cuts it at its box.
            if scroll != [0.0; 2] {
                rect = intersect_rect(rect, content);
            }
            flat.paint
                .quads
                .push(PaintQuad::fill(rect, line.color, p.clip, p.xf).with_opacity(p.opacity));
            flat.quad_tags.push(p.tag);
        }
    }

    /// Re-emit one leaf node's quads and hit rect into the cached paint
    /// list. Returns false when the cache cannot absorb the change (the node
    /// grew/lost quads, or was never flattened) and a full rebuild is
    /// needed.
    pub(crate) fn patch_node(&mut self, tag: i32) -> bool {
        let why = |reason: &str| log::debug!("leaf patch of node {tag} declined: {reason}");
        let Some(flat) = self.flat.as_mut() else {
            why("no flat cache");
            return false;
        };
        let Some(&(origin, inherited, clip)) = flat.node_ctx.get(&tag) else {
            why("not in node_ctx");
            return false;
        };
        let Some(node) = self.nodes.get(&tag) else {
            why("unknown node");
            return false;
        };
        // Gradients are resolved for the box when the list is built, so a
        // node with one is flattened again rather than patched.
        if node.text.is_some()
            || node.img.is_some()
            || node.webview.is_some()
            || node.gpu.is_some()
            || !node.children.is_empty()
            || node.shadow.is_some()
            || node.outline.is_some()
            || !node.gradients.is_empty()
        {
            why("text, image, webview, shadow, outline, gradient, or children");
            return false;
        }
        let x = origin[0] + node.frame[0];
        let y = origin[1] + node.frame[1];
        let (w, h) = (node.frame[2], node.frame[3]);
        let opacity = inherited * node.opacity;
        // A transformed leaf rebuilds: the parent's affine cannot be
        // recovered from the composed one cached for this node.
        if node.transform.is_some() {
            why("transformed leaf");
            return false;
        }
        let xf = flat.node_xf.get(&tag).copied().unwrap_or(IDENTITY);

        let p = Placed {
            tag,
            rect: [x, y, w, h],
            opacity,
            clip,
            xf,
            radii: node.radii,
        };
        let mut quads: Vec<PaintQuad> = Vec::new();
        let mut tags: Vec<i32> = Vec::new();
        emit_quads(
            &p,
            node.bg,
            node.border,
            GradientRef::NONE,
            &mut quads,
            &mut tags,
        );
        if let Some(widget) = node.widget {
            emit_widget(&p, widget, self.spinner_phase, &mut quads, &mut tags);
        }

        let start = flat.quad_tags.iter().position(|&t| t == tag);
        let old_len = match start {
            Some(s) => flat.quad_tags[s..]
                .iter()
                .take_while(|&&t| t == tag)
                .count(),
            None => 0,
        };
        if old_len != quads.len() {
            why("quad count changed");
            return false;
        }
        // Quads in a group, or ones that would make a faded leaf one, are
        // left to the rebuild: a group is decided from the whole view.
        if start.is_some_and(|s| flat.paint.quad_in_group(s))
            || (node.opacity < 1.0 && quads_need_group(&quads))
        {
            why("in or becoming an opacity group");
            return false;
        }
        let node_start = flat.node_start.get(&tag).copied().unwrap_or_default();
        if flat.paint.moved_over_earlier(node_start, &quads) {
            why("covers text or an image it did not cover before");
            return false;
        }
        if let Some(s) = start {
            flat.paint.quads[s..s + old_len].copy_from_slice(&quads);
        }
        let new_rect = hit_rect(&p);
        let hit = flat.paint.hits.iter_mut().find(|hit| hit.id == tag as u64);
        match hit {
            Some(hit) if !rect_is_empty(new_rect) => {
                hit.rect = new_rect;
                true
            }
            None if rect_is_empty(new_rect) => true,
            _ => {
                why("came into or went out of view");
                false
            }
        }
    }
}

/// Whether a node must still be walked while out of view: images load and
/// fire events from the paint list, webviews and GPU viewports keep native
/// state in sync, modals paint as separate layers, spinners drive the frame
/// loop, and decorated text can draw underlines outside its box.
fn is_keep_walking(n: &FNode) -> bool {
    (n.img.is_some() && n.svg.is_none())
        || n.webview.is_some()
        || n.gpu.is_some()
        || matches!(
            n.widget,
            Some(MutWidget::Modal { .. } | MutWidget::Spinner { .. })
        )
        || n.text.as_ref().is_some_and(|b| b.is_decorated())
}

/// Bounds of everything `n` itself can paint, in its parent's content
/// coordinates before `n.transform`: its own box, drop shadow, outline, and
/// text with shadow reach.
fn own_paint_bounds(n: &FNode) -> Option<[f32; 4]> {
    let [x, y, w, h] = n.frame;
    let mut rect = (!rect_is_empty(n.frame)).then_some(n.frame);
    if let Some(sh) = n.shadow {
        if argb_to_color(sh.argb).is_some() {
            let reach = sh.radius.max(0.0) * 3.0 + sh.spread;
            let r = [
                x + sh.offset[0] - reach,
                y + sh.offset[1] - reach,
                w + 2.0 * reach,
                h + 2.0 * reach,
            ];
            rect = union_opt(rect, (!rect_is_empty(r)).then_some(r));
        }
    }
    if let Some(outline) = n.outline {
        if argb_to_color(outline.argb).is_some() {
            let reach = outline.width + outline.offset;
            let r = [x - reach, y - reach, w + 2.0 * reach, h + 2.0 * reach];
            rect = union_opt(rect, (!rect_is_empty(r)).then_some(r));
        }
    }
    if let Some(block) = &n.text {
        let [left, top, right, bottom] = n.content_insets;
        // 1 px margin covers pixel-grid rounding in glyph cropping.
        let reach = block.shadow_reach().unwrap_or(0.0) + 1.0;
        let r = [
            x + left - reach,
            y + top - reach,
            w - left - right + 2.0 * reach,
            h - top - bottom + 2.0 * reach,
        ];
        rect = union_opt(rect, (!rect_is_empty(r)).then_some(r));
    }
    rect
}

fn union_opt(a: Option<[f32; 4]>, b: Option<[f32; 4]>) -> Option<[f32; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => Some(union_rect(a, b)),
        (a, b) => a.or(b),
    }
}

/// Whether a node takes keyboard focus: not hidden from traversal or
/// disabled, and either an accessible focus stop or an interactive kind.
fn is_focusable(node: &NodeSnapshot, hidden: bool) -> bool {
    // Plain text is readable, not a Tab stop (see takes_focus).
    let is_text = node.has_text && node.input.is_none();
    !hidden
        && !node.a11y.as_ref().map(|a| a.disabled).unwrap_or(false)
        && (node
            .a11y
            .as_ref()
            .map(|a| a.takes_focus(is_text))
            .unwrap_or(false)
            || node.input.is_some()
            || node.webview.is_some()
            || node.gpu.is_some()
            || node.scroll.is_some()
            || switch_enabled(node.widget))
}

/// The part of a node that can be hit. Hit rects are stored pre-clipped:
/// content scrolled or hidden out of view cannot receive events. Under a
/// transform the axis-aligned bounds stand in for the true shape.
fn hit_rect(p: &Placed) -> [f32; 4] {
    intersect_rect(affine_bounds(p.xf, p.rect), p.clip.rect)
}

fn emit_hit(p: &Placed, node: &NodeSnapshot, focusable: bool, pointer: bool, flat: &mut FlatCache) {
    let hit_rect = hit_rect(p);
    if !rect_is_empty(hit_rect) {
        flat.paint.hits.push(HitRect {
            id: p.tag as u64,
            rect: hit_rect,
            input: node.input.is_some(),
            webview: node.webview.is_some(),
            scroll: node.scroll.is_some(),
            focusable,
            pointer,
            modal: false,
            widget: if switch_enabled(node.widget) { 1 } else { 0 },
        });
    }
}

/// Image content, painted into the node's box.
fn emit_image(
    p: &Placed,
    img: crate::fabric::ImageRef,
    listener: Option<i32>,
    flat: &mut FlatCache,
) {
    flat.paint.images.push(PaintImage {
        tag: listener,
        src: img.source,
        rect: p.rect,
        radius: p.radii,
        opacity: p.opacity,
        resize_mode: img.resize_mode,
        tint: img.tint,
        clip: p.clip,
        xf: p.xf,
    });
}

/// A GPU viewport: its texture is drawn as an image in the node's box,
/// and the viewport itself is recorded for the GPU pass.
fn emit_gpu_viewport(
    p: &Placed,
    gpu: crate::fabric::mutation::MutGpuViewport,
    flat: &mut FlatCache,
) {
    // Separate layers preserve ordering against preceding/following Fabric UI.
    flat.paint.push_layer();
    flat.paint.images.push(PaintImage {
        tag: None,
        src: std::sync::Arc::new(ImageSource::plain(
            &crate::viewport::scene_provider::texture_key(p.tag),
        )),
        rect: p.rect,
        radius: p.radii,
        opacity: p.opacity,
        resize_mode: 2,
        tint: 0,
        clip: p.clip,
        xf: p.xf,
    });
    flat.paint
        .gpu_viewports
        .push(crate::scene::PaintGpuViewport {
            tag: p.tag,
            rect: p.rect,
            scene: gpu.scene,
            command: gpu.command,
        });
    flat.paint.push_layer();
}

/// A webview: the engine instance keyed by tag is placed over the node's
/// bounds.
fn emit_webview(p: &Placed, wv: crate::fabric::WebViewRef, flat: &mut FlatCache) {
    flat.paint.webviews.push(PaintWebView {
        tag: p.tag,
        src: wv.uri,
        rect: affine_bounds(p.xf, p.rect),
        opacity: p.opacity,
    });
}

/// A node's box without its borders and padding.
fn content_box(p: &Placed, insets: [f32; 4]) -> [f32; 4] {
    let [x, y, w, h] = p.rect;
    let [left, top, right, bottom] = insets;
    [x + left, y + top, w - left - right, h - top - bottom]
}

/// The node's text, in its content box.
fn emit_text(
    p: &Placed,
    content: [f32; 4],
    scroll: [f32; 2],
    shadow_reach: Option<f32>,
    flat: &mut FlatCache,
) {
    let [x, y, w, h] = content;
    flat.text_tags.push(p.tag);
    flat.paint.texts.push(PaintText {
        text_idx: flat.text_tags.len() - 1,
        pos: [x, y],
        size: [w, h],
        scroll,
        opacity: p.opacity,
        shadow_reach,
        clip: p.clip,
        xf: p.xf,
    });
}

/// The inside of a node's border, which is what it clips its children to,
/// and that box's corner radii.
fn padding_box(p: &Placed, widths: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    let [x, y, w, h] = p.rect;
    let [top, right, bottom, left] = widths;
    let rect = [
        x + left,
        y + top,
        (w - left - right).max(0.0),
        (h - top - bottom).max(0.0),
    ];
    let [tl, tr, br, bl] = p.radii;
    let inner = |radius: f32, a: f32, b: f32| (radius - a.max(b)).max(0.0);
    let radii = [
        inner(tl, top, left),
        inner(tr, top, right),
        inner(br, bottom, right),
        inner(bl, bottom, left),
    ];
    (rect, radii)
}

/// Quad emission shared by the full flatten and the leaf patch so the
/// two can never drift.
fn emit_quads(
    p: &Placed,
    bg: Option<Color>,
    border: Border,
    gradient: GradientRef,
    quads: &mut Vec<PaintQuad>,
    quad_tags: &mut Vec<i32>,
) {
    if bg.is_none() && !border.is_visible() && gradient.count == 0 {
        return;
    }
    let bg = bg.unwrap_or(Color::TRANSPARENT);
    quads.push(PaintQuad {
        radius: p.radii,
        border,
        gradient,
        ..PaintQuad::fill(p.rect, bg, p.clip, p.xf).with_opacity(p.opacity)
    });
    quad_tags.push(p.tag);
}

/// The outline: a border on the box grown to hold it, so its inner edge is
/// `offset` away from the node. A square corner stays square, as in CSS.
fn emit_outline(p: &Placed, outline: crate::fabric::MutOutline, flat: &mut FlatCache) {
    let Some(color) = argb_to_color(outline.argb) else {
        return;
    };
    let reach = outline.width + outline.offset;
    let [x, y, w, h] = p.rect;
    let rect = [x - reach, y - reach, w + 2.0 * reach, h + 2.0 * reach];
    if rect_is_empty(rect) {
        return;
    }
    flat.paint.quads.push(PaintQuad {
        radius: p.radii.map(|r| match r > 0.0 {
            true => (r + reach).max(0.0),
            false => 0.0,
        }),
        border: Border {
            style: outline.style,
            ..Border::uniform(outline.width, color)
        },
        ..PaintQuad::fill(rect, Color::TRANSPARENT, p.clip, p.xf).with_opacity(p.opacity)
    });
    flat.quad_tags.push(p.tag);
}

/// Drop shadow behind a node's box: one blurred quad (the shader's
/// SDF falloff) at the offset box, expanded by the blur reach so the
/// soft edge has room, plus spread.
fn emit_shadow(
    p: &Placed,
    sh: crate::fabric::MutShadow,
    quads: &mut Vec<PaintQuad>,
    quad_tags: &mut Vec<i32>,
) {
    let Placed {
        tag,
        rect,
        opacity,
        clip,
        xf,
        radii,
    } = *p;
    let Some(color) = argb_to_color(sh.argb) else {
        return;
    };
    let sigma = sh.radius.max(0.0);
    let reach = sigma * 3.0;
    let spread = sh.spread;
    let [x, y, w, h] = rect;
    let bx = x + sh.offset[0] - spread - reach;
    let by = y + sh.offset[1] - spread - reach;
    let bw = w + 2.0 * (spread + reach);
    let bh = h + 2.0 * (spread + reach);
    if bw <= 0.0 || bh <= 0.0 {
        return;
    }
    let color = color.faded(sh.opacity);
    quads.push(PaintQuad {
        radius: radii.map(|r| (r + spread).max(0.0)),
        shadow: Shadow {
            sigma: sigma.max(0.01),
            reach,
        },
        ..PaintQuad::fill([bx, by, bw, bh], color, clip, xf).with_opacity(opacity)
    });
    quad_tags.push(tag);
}
