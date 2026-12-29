//! Render-side animation: NativeAnimated direct manipulation of a node's
//! props, and ActivityIndicator spinner ticks. The spinner phase and the
//! animating flag are FabricState fields in `fabric`.

use crate::paint::color::Color;
use crate::scene::affine_mul;

use super::{argb_to_color, transform_from_ops, FabricState, MutWidget};

impl FabricState {
    /// NativeAnimated direct manipulation: patch a node's animatable
    /// props in place (no commit involved) and queue the leaf-patch or
    /// rebuild that repaints it. Keys follow RN's direct-manipulation
    /// allowlist: opacity, backgroundColor/color (int ARGB), border
    /// colors, border radii, transform (array of single-key objects).
    pub fn apply_animated(&mut self, tag: i32, props: &serde_json::Value) {
        let Some(node) = self.nodes.get_mut(&tag) else {
            return;
        };
        let Some(obj) = props.as_object() else {
            return;
        };
        let leaf = node.children.is_empty()
            && node.text.is_none()
            && node.img.is_none()
            && node.webview.is_none()
            && node.gpu.is_none()
            && node.svg.is_none();
        for (key, value) in obj {
            // An animated SVG element: every prop is an attribute.
            if let Some(element) = &mut node.svg {
                self.svg_dirty |= element.set(key, value);
                continue;
            }
            match key.as_str() {
                "opacity" => {
                    if let Some(v) = value.as_f64() {
                        node.opacity = v as f32;
                    }
                }
                "backgroundColor" => {
                    if let Some(v) = value.as_i64() {
                        node.bg = argb_to_color(v as u32);
                    }
                }
                "borderColor" => set_colors(&mut node.border.colors, value),
                "borderTopColor" => set_colors(&mut node.border.colors[..1], value),
                "borderRightColor" => set_colors(&mut node.border.colors[1..2], value),
                "borderBottomColor" => set_colors(&mut node.border.colors[2..3], value),
                "borderLeftColor" => set_colors(&mut node.border.colors[3..], value),
                "borderRadius" => {
                    if let Some(v) = value.as_f64() {
                        node.radii = [v as f32; 4];
                    }
                }
                "borderTopLeftRadius" => set_radius(&mut node.radii, 0, value),
                "borderTopRightRadius" => set_radius(&mut node.radii, 1, value),
                "borderBottomRightRadius" => set_radius(&mut node.radii, 2, value),
                "borderBottomLeftRadius" => set_radius(&mut node.radii, 3, value),
                "transform" => {
                    let size = [node.frame[2], node.frame[3]];
                    let [x, y] = node.transform_origin;
                    node.transform = value
                        .as_array()
                        .and_then(|ops| transform_from_ops(ops, size))
                        .map(|m| affine_mul([1.0, 0.0, 0.0, 1.0, x, y], m))
                        .map(|m| affine_mul(m, [1.0, 0.0, 0.0, 1.0, -x, -y]));
                }
                _ => {}
            }
        }
        // Transforms move geometry, which the leaf patch does not
        // re-derive; everything else on a leaf rides the patch path.
        if obj.contains_key("transform") {
            self.invalidate_subtree(tag);
        }
        if leaf && !obj.contains_key("transform") {
            self.pending_updates.push(tag);
        } else {
            self.pending_complex = true;
        }
        self.dirty = true;
        self.layout_dirty = true;
    }

    /// Any ActivityIndicator is animating: runners call `tick_spinners`
    /// once per display frame while this holds.
    pub fn spinners_animating(&self) -> bool {
        self.spinners_animating
    }

    /// Advance spinner animation one frame (the spinner nodes re-emit
    /// through the leaf patch path: same quad count, new alphas).
    pub fn tick_spinners(&mut self) {
        if !self.spinners_animating {
            return;
        }
        self.spinner_phase = self.spinner_phase.wrapping_add(1);
        let tags: Vec<i32> = self
            .nodes
            .iter()
            .filter(|(_, n)| {
                matches!(
                    n.widget,
                    Some(MutWidget::Spinner {
                        animating: true,
                        ..
                    })
                )
            })
            .map(|(t, _)| *t)
            .collect();
        for tag in tags {
            self.pending_updates.push(tag);
        }
        self.dirty = true;
        self.layout_dirty = true;
    }

    pub(crate) fn set_spinners_animating(&mut self, on: bool) {
        self.spinners_animating = on;
    }
}

fn set_colors(sides: &mut [Color], value: &serde_json::Value) {
    if let Some(v) = value.as_i64() {
        sides.fill(argb_to_color(v as u32).unwrap_or(Color::TRANSPARENT));
    }
}

fn set_radius(radii: &mut [f32; 4], idx: usize, value: &serde_json::Value) {
    if let Some(v) = value.as_f64() {
        radii[idx] = v as f32;
    }
}
