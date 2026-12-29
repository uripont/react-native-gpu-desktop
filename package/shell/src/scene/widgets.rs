//! Host-drawn widgets and overlays: the switch and activity indicator,
//! overlay scrollbars, the text caret and selection, and the keyboard focus
//! ring. Each emits quads in a node's box; the quad count per widget is
//! fixed so the leaf patch in `flatten` can overwrite them in place.

use crate::fabric::{argb_to_color, FabricState, FlatCache, MutWidget};
use crate::input::{CaretGeometry, CARET_WIDTH};
use crate::paint::color::Color;
use crate::scene::{affine_bounds, intersect_rect, Border, PaintQuad};

use super::flatten::Placed;

impl FabricState {
    /// A host-drawn widget. A spinner that is animating keeps the frame
    /// loop ticking; the widget's quads are emitted in the node's box.
    pub(super) fn paint_widget(&mut self, p: &Placed, widget: MutWidget, flat: &mut FlatCache) {
        if matches!(
            widget,
            MutWidget::Spinner {
                animating: true,
                ..
            }
        ) {
            self.set_spinners_animating(true);
        }
        emit_widget(
            p,
            widget,
            self.spinner_phase,
            &mut flat.paint.quads,
            &mut flat.quad_tags,
        );
    }

    /// Overlay scrollbars (macOS style): shown while scrolling, fading
    /// out after; drawn above the children, inside the viewport.
    pub(super) fn emit_scrollbars(&self, p: &Placed, offset: [f32; 2], flat: &mut FlatCache) {
        let [x, y, w, h] = p.rect;
        let now = self.frame_now.unwrap_or_else(std::time::Instant::now);
        let alpha = self
            .nodes
            .get(&p.tag)
            .and_then(|n| n.scroll_active_at)
            .map(|t| {
                let age = now.duration_since(t).as_secs_f32();
                let total = crate::fabric::SCROLLBAR_SHOW.as_secs_f32();
                if age >= total {
                    0.0
                } else {
                    ((total - age) / (total / 3.0)).min(1.0)
                }
            })
            .unwrap_or(0.0);
        if alpha > 0.0 {
            if let Some((content, viewport)) = self.scroll_metrics(p.tag) {
                let bar = |off: f32, view: f32, cont: f32| -> Option<(f32, f32)> {
                    if cont <= view + 0.5 {
                        return None;
                    }
                    let len = (view * view / cont).max(24.0).min(view);
                    let pos = (off / (cont - view)) * (view - len);
                    Some((pos, len))
                };
                let color = Color([0.5, 0.5, 0.5, 0.55 * alpha]);
                if let Some((pos, len)) = bar(offset[1], viewport[1], content[1]) {
                    flat.paint.quads.push(PaintQuad {
                        radius: [3.0; 4],
                        ..PaintQuad::fill(
                            [x + w - 8.0, y + 2.0 + pos, 6.0, len - 4.0],
                            color,
                            p.clip,
                            p.xf,
                        )
                        .with_opacity(p.opacity)
                    });
                    flat.quad_tags.push(p.tag);
                }
                if let Some((pos, len)) = bar(offset[0], viewport[0], content[0]) {
                    flat.paint.quads.push(PaintQuad {
                        radius: [3.0; 4],
                        ..PaintQuad::fill(
                            [x + 2.0 + pos, y + h - 8.0, len - 4.0, 6.0],
                            color,
                            p.clip,
                            p.xf,
                        )
                        .with_opacity(p.opacity)
                    });
                    flat.quad_tags.push(p.tag);
                }
            }
        }
    }
}

/// The boxes behind selected text.
pub(super) fn emit_selection(
    p: &Placed,
    boxes: impl Iterator<Item = [f32; 4]>,
    flat: &mut FlatCache,
) {
    for rect in boxes {
        flat.paint.quads.push(PaintQuad {
            radius: [2.0; 4],
            ..PaintQuad::fill(rect, Color([0.23, 0.51, 0.96, 0.35]), p.clip, p.xf)
                .with_opacity(p.opacity)
        });
        flat.quad_tags.push(p.tag);
    }
}

/// Focused input: selection highlight and a steady caret, over text laid
/// out in `content` and moved by `scroll`.
pub(super) fn emit_input_caret(
    p: &Placed,
    content: [f32; 4],
    scroll: [f32; 2],
    (geometry, line_height): (CaretGeometry, f32),
    argb: u32,
    flat: &mut FlatCache,
) {
    let c = argb_to_color(argb).unwrap_or(Color([0.1, 0.1, 0.1, 1.0]));
    let ox = content[0] - scroll[0];
    let oy = content[1] - scroll[1];
    let (caret_x, caret_y) = (ox + geometry.caret.0, oy + geometry.caret.1);
    let caret = [caret_x, caret_y, CARET_WIDTH, line_height];
    flat.caret = Some(affine_bounds(p.xf, caret));
    // A field cuts its text at its box.
    let selected = geometry
        .selection
        .into_iter()
        .map(|[x, y, w, h]| intersect_rect([ox + x, oy + y, w.max(2.0), h], content));
    emit_selection(p, selected, flat);
    flat.paint.quads.push(
        PaintQuad::fill(
            [
                caret_x,
                caret_y + 1.0,
                CARET_WIDTH,
                (line_height - 2.0).max(2.0),
            ],
            c,
            p.clip,
            p.xf,
        )
        .with_opacity(p.opacity),
    );
    flat.quad_tags.push(p.tag);
}

/// An enabled Switch: a focus stop, and its hit rect is marked widget 1.
pub(super) fn switch_enabled(widget: Option<MutWidget>) -> bool {
    matches!(
        widget,
        Some(MutWidget::Switch {
            disabled: false,
            ..
        })
    )
}

/// Keyboard focus ring: an outline quad around the focused node.
pub(super) fn emit_focus_ring(p: &Placed, flat: &mut FlatCache) {
    let [x, y, w, h] = p.rect;
    let radii = p.radii;
    flat.paint.quads.push(PaintQuad {
        radius: [
            radii[0] + 2.0,
            radii[1] + 2.0,
            radii[2] + 2.0,
            radii[3] + 2.0,
        ],
        border: Border::uniform(2.0, Color([0.23, 0.51, 0.96, 0.9])),
        ..PaintQuad::fill(
            [x - 2.0, y - 2.0, w + 4.0, h + 4.0],
            Color::TRANSPARENT,
            p.clip,
            p.xf,
        )
        .with_opacity(p.opacity)
    });
    flat.quad_tags.push(p.tag);
}

/// Host-drawn widgets. Switch: an iOS-style pill track with a round
/// thumb; ActivityIndicator: eight dots around a circle whose alphas
/// rotate with `phase` (one step per display frame), hidden when
/// stopped and hidesWhenStopped. The quad count per widget is fixed so
/// the leaf patch path (spinner frames) can overwrite in place.
pub(super) fn emit_widget(
    p: &Placed,
    widget: MutWidget,
    phase: u32,
    quads: &mut Vec<PaintQuad>,
    quad_tags: &mut Vec<i32>,
) {
    let Placed {
        tag,
        rect,
        opacity,
        clip,
        xf,
        ..
    } = *p;
    let [x, y, w, h] = rect;
    let mut push = |q: PaintQuad| {
        quads.push(q);
        quad_tags.push(tag);
    };
    match widget {
        MutWidget::Switch {
            on,
            disabled,
            on_color,
            thumb_color,
            off_color,
        } => {
            let track_h = h.min(31.0);
            let track_w = w.min(51.0);
            let tx = x + (w - track_w) / 2.0;
            let ty = y + (h - track_h) / 2.0;
            let dim = if disabled { 0.5 } else { 1.0 };
            let on_c = argb_to_color(on_color).unwrap_or(Color([0.20, 0.78, 0.35, 1.0]));
            let off_c = argb_to_color(off_color).unwrap_or(Color([0.47, 0.49, 0.53, 1.0]));
            let thumb = argb_to_color(thumb_color).unwrap_or(Color([1.0, 1.0, 1.0, 1.0]));
            push(PaintQuad {
                radius: [track_h / 2.0; 4],
                ..PaintQuad::fill(
                    [tx, ty, track_w, track_h],
                    (if on { on_c } else { off_c }).faded(dim),
                    clip,
                    xf,
                )
                .with_opacity(opacity)
            });
            let d = track_h - 4.0;
            let cx = if on { tx + track_w - 2.0 - d } else { tx + 2.0 };
            push(PaintQuad {
                radius: [d / 2.0; 4],
                border: Border::uniform(0.5, Color([0.0, 0.0, 0.0, 0.12 * dim])),
                ..PaintQuad::fill([cx, ty + 2.0, d, d], thumb.faded(dim), clip, xf)
                    .with_opacity(opacity)
            });
        }
        MutWidget::Spinner {
            animating,
            hides_when_stopped,
            color,
            size,
        } => {
            let hidden = !animating && hides_when_stopped;
            let c = argb_to_color(color).unwrap_or(Color([0.6, 0.6, 0.6, 1.0]));
            let s = size.max(8.0).min(w.max(size)).min(h.max(size));
            let cx = x + w / 2.0;
            let cy = y + h / 2.0;
            let r = s / 2.0 - s * 0.14;
            let dot = (s * 0.2).max(2.0);
            for i in 0..8u32 {
                let a = (i as f32) * std::f32::consts::TAU / 8.0;
                let k = ((i + 8).wrapping_sub(phase / 3 % 8)) % 8;
                let alpha = if hidden {
                    0.0
                } else {
                    0.25 + 0.75 * (k as f32 / 7.0)
                };
                push(PaintQuad {
                    radius: [dot / 2.0; 4],
                    ..PaintQuad::fill(
                        [
                            cx + a.cos() * r - dot / 2.0,
                            cy + a.sin() * r - dot / 2.0,
                            dot,
                            dot,
                        ],
                        c.faded(alpha),
                        clip,
                        xf,
                    )
                    .with_opacity(opacity)
                });
            }
        }
        MutWidget::Modal { .. } | MutWidget::Masked => {}
    }
}
