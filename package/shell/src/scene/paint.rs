//! Paint commands: quads, images, positioned text and hit rects.

use crate::paint::color::Color;

use super::gradient::{GpuGradientLayer, GpuGradientStop, GradientRef};

pub fn union_rect(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x0 = a[0].min(b[0]);
    let y0 = a[1].min(b[1]);
    let x1 = (a[0] + a[2]).max(b[0] + b[2]);
    let y1 = (a[1] + a[3]).max(b[1] + b[3]);
    [x0, y0, x1 - x0, y1 - y0]
}

/// What a primitive is clipped to by the views around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    /// Bounds in logical pixels on the surface, so most clipping (and hit
    /// testing) needs nothing else.
    pub rect: [f32; 4],
    /// The innermost clip a plain rect cannot say, as an index into
    /// `PaintList::clips` plus one; 0 for none.
    pub shape: u32,
}

impl Clip {
    /// Large enough that nothing real is cut, so primitives carry a plain
    /// rect instead of an Option.
    pub const NONE: Clip = Clip {
        rect: [-1.0e9, -1.0e9, 2.0e9, 2.0e9],
        shape: 0,
    };
}

/// A clip with rounded corners, or one turned by a transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipShape {
    pub rect: [f32; 4],
    pub radius: [f32; 4],
    pub xf: [f32; 6],
    /// The clip shape around this one, as in `Clip::shape`.
    pub parent: u32,
}

/// Intersection; width/height go non-positive when disjoint.
pub fn intersect_rect(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    [x0, y0, x1 - x0, y1 - y0]
}

pub fn rect_is_empty(r: [f32; 4]) -> bool {
    r[2] <= 0.0 || r[3] <= 0.0
}

/// The identity affine (a, b, c, d, tx, ty).
pub const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// Compose two affines: `a * b` applies `b` first, then `a`.
pub fn affine_mul(a: [f32; 6], b: [f32; 6]) -> [f32; 6] {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

pub fn affine_apply(m: [f32; 6], p: [f32; 2]) -> [f32; 2] {
    [
        m[0] * p[0] + m[2] * p[1] + m[4],
        m[1] * p[0] + m[3] * p[1] + m[5],
    ]
}

/// A transform `m` applied about a point (the node center): T(c) m T(-c).
pub fn affine_about(m: [f32; 6], c: [f32; 2]) -> [f32; 6] {
    let t = affine_mul(m, [1.0, 0.0, 0.0, 1.0, -c[0], -c[1]]);
    affine_mul([1.0, 0.0, 0.0, 1.0, c[0], c[1]], t)
}

/// The affine that undoes `m`, or none when `m` flattens everything.
pub fn affine_invert(m: [f32; 6]) -> Option<[f32; 6]> {
    let [a, b, c, d, tx, ty] = m;
    let det = a * d - b * c;
    if det.abs() < 1.0e-9 {
        return None;
    }
    Some([
        d / det,
        -b / det,
        -c / det,
        a / det,
        (c * ty - d * tx) / det,
        (b * tx - a * ty) / det,
    ])
}

/// Whether two rects share more than a rounding error's worth of area.
pub(super) fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    let [_, _, w, h] = intersect_rect(a, b);
    w > 0.5 && h > 0.5
}

/// Axis-aligned bounds of a rect under an affine.
pub fn affine_bounds(m: [f32; 6], r: [f32; 4]) -> [f32; 4] {
    if m == IDENTITY {
        return r;
    }
    let pts = [
        affine_apply(m, [r[0], r[1]]),
        affine_apply(m, [r[0] + r[2], r[1]]),
        affine_apply(m, [r[0], r[1] + r[3]]),
        affine_apply(m, [r[0] + r[2], r[1] + r[3]]),
    ];
    let x0 = pts.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
    let y0 = pts.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let x1 = pts.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
    let y1 = pts.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
    [x0, y0, x1 - x0, y1 - y0]
}

/// RN `borderStyle`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BorderStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

/// A box's border. Sides are in the order top, right, bottom, left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    pub widths: [f32; 4],
    pub colors: [Color; 4],
    pub style: BorderStyle,
}

impl Border {
    pub const NONE: Border = Border::uniform(0.0, Color::TRANSPARENT);

    /// The same solid line on every side.
    pub const fn uniform(width: f32, color: Color) -> Self {
        Border {
            widths: [width; 4],
            colors: [color; 4],
            style: BorderStyle::Solid,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.widths
            .iter()
            .zip(&self.colors)
            .any(|(width, color)| *width > 0.0 && color.0[3] > 0.0)
    }
}

/// Makes a quad a drop shadow: its rect is the shadow's box expanded by
/// `reach`, and its `bg` the color where the shadow is fullest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// The blur, in logical pixels; 0 for a quad that is no shadow.
    pub sigma: f32,
    pub reach: f32,
}

impl Shadow {
    pub const NONE: Shadow = Shadow {
        sigma: 0.0,
        reach: 0.0,
    };
}

/// A rounded, optionally bordered rectangle in logical pixels.
#[derive(Clone, Copy)]
pub struct PaintQuad {
    pub rect: [f32; 4],
    pub radius: [f32; 4],
    pub bg: Color,
    pub border: Border,
    pub shadow: Shadow,
    pub clip: Clip,
    /// Affine (logical px -> logical px) the rect is drawn under; the
    /// inherited transform composition. IDENTITY when untransformed.
    pub xf: [f32; 6],
    /// Background gradients painted over `bg` (see `PaintList::gradients`).
    pub gradient: GradientRef,
    /// The alpha of the finished quad, border over background, is scaled
    /// by this, so a box with both fades as one.
    pub opacity: f32,
}

impl PaintQuad {
    /// A square-cornered box of one color.
    pub fn fill(rect: [f32; 4], bg: Color, clip: Clip, xf: [f32; 6]) -> Self {
        PaintQuad {
            rect,
            radius: [0.0; 4],
            bg,
            border: Border::NONE,
            shadow: Shadow::NONE,
            clip,
            xf,
            gradient: GradientRef::NONE,
            opacity: 1.0,
        }
    }

    pub fn with_opacity(self, opacity: f32) -> Self {
        PaintQuad { opacity, ..self }
    }

    /// Whether the quad paints all of `area` in its one color, hiding what is
    /// under it.
    pub fn fills(&self, area: [f32; 4]) -> bool {
        // Sizes come through a scale factor, so give them a rounding error.
        let holds = |r: [f32; 4]| {
            const SLACK: f32 = 1.0e-3;
            r[0] <= area[0] + SLACK
                && r[1] <= area[1] + SLACK
                && r[0] + r[2] >= area[0] + area[2] - SLACK
                && r[1] + r[3] >= area[1] + area[3] - SLACK
        };
        self.bg.0[3] >= 1.0
            && self.opacity >= 1.0
            && self.radius == [0.0; 4]
            && !self.border.is_visible()
            && self.shadow.sigma <= 0.0
            && self.gradient.count == 0
            && self.xf == IDENTITY
            && self.clip.shape == 0
            && holds(self.rect)
            && holds(self.clip.rect)
    }

    /// The area the quad visibly paints, or none when it is invisible. A
    /// shadow counts up to half its blur, where it has all but faded.
    pub(super) fn covers(&self) -> Option<[f32; 4]> {
        self.shown(self.shadow.reach / 2.0)
    }

    /// Everything the quad can paint, a shadow's whole blur included.
    pub(super) fn extent(&self) -> Option<[f32; 4]> {
        self.shown(0.0)
    }

    /// The quad's rect, with `fade` taken off every side.
    fn shown(&self, fade: f32) -> Option<[f32; 4]> {
        let empty = self.bg.0[3] <= 0.0 && !self.border.is_visible() && self.gradient.count == 0;
        if self.opacity <= 0.0 || empty {
            return None;
        }
        let [x, y, w, h] = self.rect;
        let rect = [x + fade, y + fade, w - 2.0 * fade, h - 2.0 * fade];
        Some(intersect_rect(affine_bounds(self.xf, rect), self.clip.rect))
    }
}

pub struct PaintText {
    pub text_idx: usize,
    /// The box the text is laid out and shows in.
    pub pos: [f32; 2],
    pub size: [f32; 2],
    /// How far the text has moved up and left inside its box.
    pub scroll: [f32; 2],
    pub opacity: f32,
    /// How far a span's shadow reaches past the box, when one casts it.
    pub shadow_reach: Option<f32>,
    pub clip: Clip,
    /// Inherited affine (see PaintQuad::xf).
    pub xf: [f32; 6],
}

impl PaintText {
    /// Where the text starts: outside its box once it has scrolled.
    pub(crate) fn origin(&self) -> [f32; 2] {
        [self.pos[0] - self.scroll[0], self.pos[1] - self.scroll[1]]
    }

    pub(super) fn covers(&self) -> [f32; 4] {
        self.reaching(0.0)
    }

    /// Everything the text can paint, its shadows included.
    pub(super) fn extent(&self) -> [f32; 4] {
        self.reaching(self.shadow_reach.unwrap_or(0.0))
    }

    /// The text's box grown by `reach` on every side.
    fn reaching(&self, reach: f32) -> [f32; 4] {
        let ([x, y], [w, h]) = (self.pos, self.size);
        let grown = [x - reach, y - reach, w + 2.0 * reach, h + 2.0 * reach];
        intersect_rect(affine_bounds(self.xf, grown), self.clip.rect)
    }
}

/// Where an image comes from, and the request its download makes (RN's
/// `source` headers, method and body). Images are keyed by all of it: two
/// sources that differ only in their headers are two images.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ImageSource {
    /// File path (absolute, or relative to the bundle's directory),
    /// file://, data:image/...;base64,, blob:, or http(s)://.
    pub uri: String,
    /// Request headers, in the order the app gave them.
    pub headers: Vec<(String, String)>,
    /// HTTP method; empty for GET.
    pub method: String,
    /// Request body; empty for none.
    pub body: Vec<u8>,
}

impl ImageSource {
    /// A source that asks for nothing but its URI.
    pub fn plain(uri: &str) -> Self {
        Self {
            uri: uri.to_owned(),
            ..Self::default()
        }
    }
}

/// An image in logical pixels. The painter resolves and decodes `src`
/// (lazily, cached) and draws it into `rect` per `resize_mode`, inside the
/// rect's rounded corners.
pub struct PaintImage {
    /// The `<Image>` view, told how loading goes; None for a GPU viewport.
    pub tag: Option<i32>,
    pub src: std::sync::Arc<ImageSource>,
    pub rect: [f32; 4],
    pub radius: [f32; 4],
    pub opacity: f32,
    /// ImageResizeMode: 0 cover, 1 contain, 2 stretch, 3 center,
    /// 4 repeat, 5 none.
    pub resize_mode: u8,
    /// ARGB tint; 0 = untinted.
    pub tint: u32,
    pub clip: Clip,
    /// Inherited affine (see PaintQuad::xf).
    pub xf: [f32; 6],
}

impl PaintImage {
    pub(super) fn covers(&self) -> [f32; 4] {
        intersect_rect(affine_bounds(self.xf, self.rect), self.clip.rect)
    }
}

/// A webview's place in the frame, in logical pixels. The webview
/// manager diffs this list against its live native views each frame and
/// positions each over its rect.
pub struct PaintWebView {
    /// Fabric tag: the stable identity an engine instance keys on.
    pub tag: i32,
    pub src: std::sync::Arc<str>,
    pub rect: [f32; 4],
    pub opacity: f32,
}

/// Hit-testing rect for a node with event handlers, in logical pixels and
/// paint order (topmost last).
#[derive(Clone)]
pub struct HitRect {
    pub id: u64,
    pub rect: [f32; 4],
    /// Node is a TextInput: clicking it takes keyboard focus.
    pub input: bool,
    /// Node is a webview: pointer and key events over it route to the
    /// native view instead of RN dispatch.
    pub webview: bool,
    /// Node takes keyboard focus in traversal: RN `accessible` (what
    /// Pressable and TextInput set), plus inputs, webviews, and
    /// scrollables, minus disabled or accessibility-hidden nodes.
    pub focusable: bool,
    /// The pointer can hit this node (RN `pointerEvents`); the keyboard
    /// reaches it either way.
    pub pointer: bool,
    /// This is an open modal's own region: it covers the surface, and
    /// input reaches only what follows it.
    pub modal: bool,
    /// Host-drawn widget kind (1 = Switch): a click or Enter/Space
    /// activates it directly instead of RN touch dispatch.
    pub widget: u8,
    /// Node is a ScrollView: wheel input over it scrolls it. The rect
    /// is already clipped by ancestors, so hidden content cannot hit.
    pub scroll: bool,
}

#[derive(Clone)]
pub struct PaintGpuViewport {
    pub tag: i32,
    pub rect: [f32; 4],
    pub scene: String,
    pub command: String,
}

/// A run of primitives drawn apart from the rest and faded as one. They
/// are a range of whole layers (see `PaintList::layer_span`).
pub struct PaintGroup {
    /// How strongly it shows, relative to the group around it.
    pub opacity: f32,
    /// Everything it can paint, in logical pixels on the surface.
    pub bounds: [f32; 4],
    /// Where its primitives start and end, as (quads, images, texts).
    pub from: [usize; 3],
    pub to: [usize; 3],
    /// It is not laid over what is around it but cuts it to its own shape:
    /// the group around it keeps only what this one's alpha covers.
    pub mask: bool,
}

#[derive(Default)]
pub struct PaintList {
    pub quads: Vec<PaintQuad>,
    pub images: Vec<PaintImage>,
    pub texts: Vec<PaintText>,
    pub webviews: Vec<PaintWebView>,
    pub gpu_viewports: Vec<PaintGpuViewport>,
    pub hits: Vec<HitRect>,
    /// The clips that are more than a rect (see `Clip::shape`).
    pub clips: Vec<ClipShape>,
    /// Background gradient layers, as `GradientRef` ranges index them, and
    /// the stops each layer reads.
    pub gradients: Vec<GpuGradientLayer>,
    pub gradient_stops: Vec<GpuGradientStop>,
    /// Paint layers: the painter draws quads, then images, then text
    /// per layer, so a layer's quads occlude everything below it. A new
    /// one starts for a modal host, around a GPU viewport, and wherever a
    /// node covers text or an image painted before it (`finish_node`).
    /// Each entry marks where a layer starts as (quads, images, texts)
    /// indices; layer 0 is implicit.
    pub layers: Vec<[usize; 3]>,
    /// The opacity groups, each drawn apart and then faded as one: inner
    /// ones before the ones around them. See `groups`.
    pub groups: Vec<PaintGroup>,
    /// What the current layer's images and texts cover, by node finished.
    layer_images: Vec<[f32; 4]>,
    layer_texts: Vec<[f32; 4]>,
}

impl PaintList {
    /// The clip for what is inside `rect`, a box with rounded corners
    /// under the affine `xf`, which is itself clipped to `outer`.
    pub fn clip_to(&mut self, outer: Clip, rect: [f32; 4], radius: [f32; 4], xf: [f32; 6]) -> Clip {
        let mut shape = outer.shape;
        let turned = xf[1] != 0.0 || xf[2] != 0.0;
        if turned || radius.iter().any(|r| *r > 0.0) {
            self.clips.push(ClipShape {
                rect,
                radius,
                xf,
                parent: outer.shape,
            });
            shape = self.clips.len() as u32;
        }
        Clip {
            rect: intersect_rect(outer.rect, affine_bounds(xf, rect)),
            shape,
        }
    }

    /// Start a new layer at the current end of every primitive list.
    pub fn push_layer(&mut self) {
        self.start_layer(self.end());
    }

    pub(super) fn start_layer(&mut self, at: [usize; 3]) {
        // A second layer from the same place would stay empty.
        if self.layers.last() != Some(&at) {
            self.layers.push(at);
        }
        self.layer_images.clear();
        self.layer_texts.clear();
    }

    /// The current end of every primitive list, as (quads, images, texts).
    pub fn end(&self) -> [usize; 3] {
        [self.quads.len(), self.images.len(), self.texts.len()]
    }

    /// Called once a node's own primitives, everything from `start` on,
    /// are in the lists. Inside a layer quads paint first and text last,
    /// so when they cover an earlier node's image or text they need a
    /// layer of their own to stay above it.
    pub fn finish_node(&mut self, start: [usize; 3]) {
        let [q, i, t] = start;
        let over = |rect: [f32; 4], below: &[[f32; 4]]| below.iter().any(|b| overlaps(rect, *b));
        let covers = self.quads[q..]
            .iter()
            .filter_map(PaintQuad::covers)
            .any(|r| over(r, &self.layer_images) || over(r, &self.layer_texts))
            || self.images[i..]
                .iter()
                .any(|image| over(image.covers(), &self.layer_texts));
        if covers {
            self.start_layer(start);
        }
        let shown = |r: &[f32; 4]| !rect_is_empty(*r);
        self.layer_images.extend(
            self.images[i..]
                .iter()
                .map(PaintImage::covers)
                .filter(shown),
        );
        self.layer_texts
            .extend(self.texts[t..].iter().map(PaintText::covers).filter(shown));
    }

    /// Whether `quads`, repainted in place for the node that starts at
    /// `start`, now cover an image or text painted before them in their
    /// layer.
    pub fn moved_over_earlier(&self, start: [usize; 3], quads: &[PaintQuad]) -> bool {
        let [_, i, t] = start;
        let layer = self
            .layers
            .iter()
            .rev()
            .find(|l| l.iter().zip(start).all(|(a, b)| *a <= b))
            .copied()
            .unwrap_or([0; 3]);
        quads.iter().filter_map(PaintQuad::covers).any(|r| {
            self.images[layer[1]..i]
                .iter()
                .any(|image| overlaps(r, image.covers()))
                || self.texts[layer[2]..t]
                    .iter()
                    .any(|text| overlaps(r, text.covers()))
        })
    }

    /// Layer boundaries as (start, end) index ranges per primitive kind,
    /// layer 0 first.
    pub fn layer_ranges(&self) -> Vec<[(usize, usize); 3]> {
        let mut out = Vec::with_capacity(self.layers.len() + 1);
        let mut prev = [0usize; 3];
        for l in self.layers.iter().chain(std::iter::once(&[
            self.quads.len(),
            self.images.len(),
            self.texts.len(),
        ])) {
            out.push([(prev[0], l[0]), (prev[1], l[1]), (prev[2], l[2])]);
            prev = *l;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad() -> PaintQuad {
        PaintQuad::fill([0.0; 4], Color::TRANSPARENT, Clip::NONE, IDENTITY)
    }

    fn text(text_idx: usize) -> PaintText {
        PaintText {
            text_idx,
            pos: [0.0; 2],
            size: [0.0; 2],
            scroll: [0.0; 2],
            opacity: 1.0,
            shadow_reach: None,
            clip: Clip::NONE,
            xf: IDENTITY,
        }
    }

    #[test]
    fn a_gradient_over_a_clear_background_still_covers_its_box() {
        let mut gradient_only = quad();
        gradient_only.rect = [1.0, 2.0, 30.0, 40.0];
        assert!(gradient_only.covers().is_none());
        gradient_only.gradient.count = 1;
        assert_eq!(gradient_only.covers(), Some([1.0, 2.0, 30.0, 40.0]));
    }

    #[test]
    fn union_covers_both_rects() {
        assert_eq!(
            union_rect([0.0, 0.0, 10.0, 10.0], [5.0, 5.0, 10.0, 10.0]),
            [0.0, 0.0, 15.0, 15.0]
        );
    }

    #[test]
    fn disjoint_rects_intersect_to_an_empty_rect() {
        let r = intersect_rect([0.0, 0.0, 10.0, 10.0], [20.0, 0.0, 5.0, 5.0]);
        assert!(rect_is_empty(r));
    }

    #[test]
    fn overlapping_rects_intersect_to_their_overlap() {
        assert_eq!(
            intersect_rect([0.0, 0.0, 10.0, 10.0], [5.0, 5.0, 10.0, 10.0]),
            [5.0, 5.0, 5.0, 5.0]
        );
        assert!(!rect_is_empty([5.0, 5.0, 5.0, 5.0]));
    }

    #[test]
    fn affine_about_keeps_the_pivot_fixed() {
        // A 90-degree turn about (50, 50): the pivot stays put and the
        // point 10px right of it lands 10px below.
        let turn = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0];
        let m = affine_about(turn, [50.0, 50.0]);
        assert_eq!(affine_apply(m, [50.0, 50.0]), [50.0, 50.0]);
        assert_eq!(affine_apply(m, [60.0, 50.0]), [50.0, 60.0]);
    }

    #[test]
    fn an_inverted_affine_leads_back() {
        let m = [0.0, 2.0, -3.0, 1.0, 7.0, -4.0];
        let back = affine_invert(m).unwrap();
        let p = affine_apply(back, affine_apply(m, [5.0, 9.0]));
        assert!((p[0] - 5.0).abs() < 1e-4 && (p[1] - 9.0).abs() < 1e-4);
        assert!(affine_invert([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]).is_none());
    }

    #[test]
    fn only_a_rounded_or_turned_clip_needs_a_shape() {
        let mut list = PaintList::default();
        let square = list.clip_to(Clip::NONE, [0.0, 0.0, 50.0, 50.0], [0.0; 4], IDENTITY);
        assert_eq!((square.rect, square.shape), ([0.0, 0.0, 50.0, 50.0], 0));

        let round = list.clip_to(square, [10.0, 10.0, 90.0, 20.0], [4.0; 4], IDENTITY);
        assert_eq!((round.rect, round.shape), ([10.0, 10.0, 40.0, 20.0], 1));

        // A quarter turn about the origin, inside the rounded one.
        let turn = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0];
        let turned = list.clip_to(round, [15.0, -30.0, 5.0, 10.0], [0.0; 4], turn);
        assert_eq!((turned.rect, turned.shape), ([20.0, 15.0, 10.0, 5.0], 2));
        assert_eq!(list.clips[1].parent, 1);

        // Square again: the shapes around it still apply.
        let inner = list.clip_to(turned, [0.0, 0.0, 50.0, 50.0], [0.0; 4], IDENTITY);
        assert_eq!(inner.shape, 2);
    }

    #[test]
    fn affine_mul_applies_the_right_operand_first() {
        let translate = [1.0, 0.0, 0.0, 1.0, 10.0, 0.0];
        let scale = [2.0, 0.0, 0.0, 2.0, 0.0, 0.0];
        // Scale first, then translate: (1,0) -> (2,0) -> (12,0).
        assert_eq!(
            affine_apply(affine_mul(translate, scale), [1.0, 0.0]),
            [12.0, 0.0]
        );
    }

    #[test]
    fn bounds_of_a_rotated_rect_enclose_its_corners() {
        // (x, y) -> (-y, x) maps the 10x20 rect at the origin to x in
        // [-20, 0], y in [0, 10].
        let turn = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0];
        assert_eq!(
            affine_bounds(turn, [0.0, 0.0, 10.0, 20.0]),
            [-20.0, 0.0, 20.0, 10.0]
        );
    }

    #[test]
    fn identity_bounds_return_the_rect_unchanged() {
        let r = [3.0, 4.0, 5.0, 6.0];
        assert_eq!(affine_bounds(IDENTITY, r), r);
    }

    #[test]
    fn layer_ranges_split_each_primitive_list_at_layer_starts() {
        let mut list = PaintList {
            quads: vec![quad(), quad()],
            texts: vec![text(0)],
            ..PaintList::default()
        };
        list.push_layer();
        list.quads.push(quad());
        list.texts.push(text(1));
        assert_eq!(
            list.layer_ranges(),
            vec![[(0, 2), (0, 0), (0, 1)], [(2, 3), (0, 0), (1, 2)]]
        );
    }

    #[test]
    fn a_list_without_layers_is_one_range() {
        let list = PaintList {
            quads: vec![quad(); 3],
            ..PaintList::default()
        };
        assert_eq!(list.layer_ranges(), vec![[(0, 3), (0, 0), (0, 0)]]);
    }
}
