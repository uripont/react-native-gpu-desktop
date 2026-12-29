//! Background-image gradients resolved for one box. The CSS geometry (corner
//! directions, radial sizes, stop positions with their fixup and transition
//! hints) is worked out here, as React Native's iOS code does, and the GPU
//! gets a line or radial transform plus premultiplied sRGB stops.

use crate::fabric::{
    MutDirection, MutGradient, MutLength, MutRadialPosition, MutRadialSize, MutStop,
};
use crate::paint::color::Color;

use super::paint::PaintList;

/// A radius below this stands for zero, so a degenerate box divides safely.
const MIN_RADIUS: f32 = 1.0e-3;

/// One gradient layer as the shader reads it (`GradientLayer` in
/// gradient.wgsl).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuGradientLayer {
    /// 0 for a linear gradient, 1 for a radial one.
    pub radial: u32,
    /// The layer's stops in `PaintList::gradient_stops`.
    pub first: u32,
    pub count: u32,
    pub _pad: u32,
    /// Linear: the start point and the step, so that the line parameter is
    /// `dot(p - start, step)`. Radial: the center and the inverse radii, so
    /// that it is `length((p - center) * inverse)`. Box px, from its corner.
    pub geom: [f32; 4],
}

/// One stop as the shader reads it (`GradientStop` in gradient.wgsl): a
/// position on the line, and a premultiplied sRGB color.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuGradientStop {
    pub position: f32,
    pub _pad: [f32; 3],
    pub color: [f32; 4],
}

impl GpuGradientStop {
    /// The color is sRGB, as CSS gives it, and premultiplied by its alpha.
    fn new(color: Color, at: f32) -> Self {
        let [r, g, b, a] = color.0;
        GpuGradientStop {
            position: at,
            _pad: [0.0; 3],
            color: [r * a, g * a, b * a, a],
        }
    }
}

/// The layers a quad paints: a range of `PaintList::gradients`, first on top.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GradientRef {
    pub first: u32,
    pub count: u32,
}

impl GradientRef {
    /// A quad with no gradient.
    pub const NONE: GradientRef = GradientRef { first: 0, count: 0 };
}

impl PaintList {
    /// Resolves a `w` x `h` box's background gradients and adds them to the
    /// list. Layers with no stops paint nothing.
    pub fn add_gradients(&mut self, gradients: &[MutGradient], [w, h]: [f32; 2]) -> GradientRef {
        let first = self.gradients.len() as u32;
        for gradient in gradients {
            let Some((mut layer, stops)) = resolve(gradient, [w, h]) else {
                continue;
            };
            layer.first = self.gradient_stops.len() as u32;
            layer.count = stops.len() as u32;
            self.gradient_stops.extend(stops);
            self.gradients.push(layer);
        }
        GradientRef {
            first,
            count: self.gradients.len() as u32 - first,
        }
    }
}

/// One layer's geometry and stops, or None when it has no stops.
fn resolve(
    gradient: &MutGradient,
    [w, h]: [f32; 2],
) -> Option<(GpuGradientLayer, Vec<GpuGradientStop>)> {
    // The line's length is what px stop positions are measured against.
    let (radial, geom, line, stops) = match gradient {
        MutGradient::Linear { direction, stops } => {
            let (start, end) = line_points(*direction, [w, h]);
            (0, linear_geom(start, end), distance(start, end), stops)
        }
        MutGradient::Radial {
            circle,
            size,
            position,
            stops,
        } => {
            let (center, radii) = radial_shape(*circle, *size, *position, [w, h]);
            let line = radii[0].max(radii[1]);
            (1, radial_geom(center, radii), line, stops)
        }
    };
    if stops.is_empty() {
        return None;
    }
    let stops = expand_hints(fix_positions(stops, line))
        .into_iter()
        .map(|s| GpuGradientStop::new(s.color.unwrap_or(Color::TRANSPARENT), s.at))
        .collect();
    let layer = GpuGradientLayer {
        radial,
        first: 0,
        count: 0,
        _pad: 0,
        geom,
    };
    Some((layer, stops))
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}

/// The start and end of a linear gradient's line in box px. The line runs
/// through the center at the CSS angle (0 points up, clockwise), and is long
/// enough for its ends to pass the corners: |w sin| + |h cos|.
fn line_points(direction: MutDirection, [w, h]: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    // The corner keywords are the angles at which the 50% line runs through
    // the two corners the keyword does not name.
    let angle = match direction {
        MutDirection::Angle(degrees) => degrees,
        MutDirection::ToTopRight => 90.0 - w.atan2(h).to_degrees(),
        MutDirection::ToBottomRight => 90.0 + w.atan2(h).to_degrees(),
        MutDirection::ToTopLeft => 270.0 + w.atan2(h).to_degrees(),
        MutDirection::ToBottomLeft => 180.0 + h.atan2(w).to_degrees(),
    };
    let (sin, cos) = angle.to_radians().sin_cos();
    let half = (w * sin.abs() + h * cos.abs()) / 2.0;
    // Screen y points down, so the CSS "up" is negative y.
    let (dx, dy) = (sin * half, -cos * half);
    let center = [w / 2.0, h / 2.0];
    (
        [center[0] - dx, center[1] - dy],
        [center[0] + dx, center[1] + dy],
    )
}

/// The shader's linear geometry: t = dot(p - start, step) is 0 at `start`
/// and 1 at `end`. A zero-length line gets a zero step (t = 0 throughout).
fn linear_geom(start: [f32; 2], end: [f32; 2]) -> [f32; 4] {
    let d = [end[0] - start[0], end[1] - start[1]];
    let len2 = d[0] * d[0] + d[1] * d[1];
    let step = if len2 > 0.0 {
        [d[0] / len2, d[1] / len2]
    } else {
        [0.0; 2]
    };
    [start[0], start[1], step[0], step[1]]
}

/// The shader's radial geometry: t = |(p - center) / radii| is 1 on the
/// ending shape.
fn radial_geom(center: [f32; 2], radii: [f32; 2]) -> [f32; 4] {
    [center[0], center[1], 1.0 / radii[0], 1.0 / radii[1]]
}

/// The center and radii (x, y) of a radial gradient's ending shape, in box
/// px. Sizes and positions follow RN's iOS code, which follows CSS.
fn radial_shape(
    circle: bool,
    size: MutRadialSize,
    position: MutRadialPosition,
    [w, h]: [f32; 2],
) -> ([f32; 2], [f32; 2]) {
    let center = [
        side_offset(position.left, position.right, w),
        side_offset(position.top, position.bottom, h),
    ];
    let radii = match size {
        MutRadialSize::ClosestSide => side_radii(center, [w, h], circle, true),
        MutRadialSize::FarthestSide => side_radii(center, [w, h], circle, false),
        MutRadialSize::ClosestCorner => corner_radii(center, [w, h], circle, true),
        MutRadialSize::FarthestCorner => corner_radii(center, [w, h], circle, false),
        MutRadialSize::Explicit(x, y) => {
            let (rx, ry) = (resolve_length(x, w), resolve_length(y, h));
            if circle {
                let r = rx.max(ry);
                [r, r]
            } else {
                [rx, ry]
            }
        }
    };
    (center, radii.map(|r| r.max(MIN_RADIUS)))
}

/// A center coordinate from the side it is set against: from the near side
/// when that is set, else from the far side, else the middle.
fn side_offset(near: Option<MutLength>, far: Option<MutLength>, side: f32) -> f32 {
    match (near, far) {
        (Some(near), _) => resolve_length(near, side),
        (None, Some(far)) => side - resolve_length(far, side),
        (None, None) => side / 2.0,
    }
}

/// A length in px, or a percent of `side`.
fn resolve_length(length: MutLength, side: f32) -> f32 {
    match length {
        MutLength::Px(px) => px,
        MutLength::Percent(percent) => side * percent / 100.0,
    }
}

/// The radii that reach the nearest or the farthest side. A circle takes
/// the smaller (nearest) or larger (farthest) of the two.
fn side_radii(center: [f32; 2], [w, h]: [f32; 2], circle: bool, nearest: bool) -> [f32; 2] {
    let pick = |a: f32, b: f32| if nearest { a.min(b) } else { a.max(b) };
    let rx = pick(center[0], w - center[0]);
    let ry = pick(center[1], h - center[1]);
    if circle {
        let r = pick(rx, ry);
        [r, r]
    } else {
        [rx, ry]
    }
}

/// The radii through the nearest or the farthest corner. An ellipse keeps
/// the aspect ratio of the side radii, as CSS says.
fn corner_radii(center: [f32; 2], [w, h]: [f32; 2], circle: bool, nearest: bool) -> [f32; 2] {
    let corners = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    let dist = |c: [f32; 2]| distance(center, c);
    let mut corner = corners[0];
    for &c in &corners[1..] {
        let better = if nearest {
            dist(c) < dist(corner)
        } else {
            dist(c) > dist(corner)
        };
        if better {
            corner = c;
        }
    }
    if circle {
        let d = dist(corner);
        return [d, d];
    }
    let side = side_radii(center, [w, h], false, nearest);
    ellipse_through(
        [corner[0] - center[0], corner[1] - center[1]],
        side[0] / side[1],
    )
}

/// The radii of an ellipse with aspect ratio `aspect` (x over y) that
/// passes through the offset `d` from its center. Degenerate aspects give
/// zero radii.
fn ellipse_through(d: [f32; 2], aspect: f32) -> [f32; 2] {
    if !aspect.is_finite() || aspect == 0.0 {
        return [0.0, 0.0];
    }
    let a = (d[0] * d[0] + d[1] * d[1] * aspect * aspect).sqrt();
    [a, a / aspect]
}

/// A stop's position on the line, in line units: px over the line's length,
/// or a percent as a fraction. None when the stop names no position.
fn stop_position(length: Option<MutLength>, line: f32) -> Option<f32> {
    match length? {
        MutLength::Px(px) => Some(px / line.max(f32::MIN_POSITIVE)),
        MutLength::Percent(percent) => Some(percent / 100.0),
    }
}

/// A stop with its position worked out. A transition hint has no color.
#[derive(Clone, Copy, Debug)]
struct Fixed {
    color: Option<Color>,
    at: f32,
}

/// The stops with their positions set as CSS asks (color stop fixup): an
/// unpositioned first stop sits at 0 and an unpositioned last one at 1; a
/// position before its predecessor's is raised to it; and unpositioned
/// stops between two positioned ones are spread evenly between them.
fn fix_positions(stops: &[MutStop], line: f32) -> Vec<Fixed> {
    let last = stops.len() - 1;
    let mut at: Vec<Option<f32>> = Vec::with_capacity(stops.len());
    let mut highest = 0.0_f32;
    for (i, stop) in stops.iter().enumerate() {
        let own = stop_position(stop.position, line).or(match i {
            0 => Some(0.0),
            _ if i == last => Some(1.0),
            _ => None,
        });
        let raised = own.map(|p| p.max(highest));
        if let Some(p) = raised {
            highest = p;
        }
        at.push(raised);
    }
    let mut prev = 0;
    for i in 1..at.len() {
        let Some(end) = at[i] else {
            continue;
        };
        let start = at[prev].unwrap_or(0.0);
        let gap = i - prev - 1;
        let step = (end - start) / (gap + 1) as f32;
        for j in 1..=gap {
            at[prev + j] = Some(start + step * j as f32);
        }
        prev = i;
    }
    stops
        .iter()
        .zip(at)
        .map(|(stop, at)| Fixed {
            color: stop.color,
            at: at.unwrap_or(1.0),
        })
        .collect()
}

/// Expands each transition hint (a stop with no color, between two colored
/// ones) into nine colored stops that follow CSS's midpoint curve, as iOS
/// does. A hint at the midpoint is linear already, so it simply goes.
fn expand_hints(mut stops: Vec<Fixed>) -> Vec<Fixed> {
    let mut x = 1;
    while x + 1 < stops.len() {
        if stops[x].color.is_some() {
            x += 1;
            continue;
        }
        let (left, hint, right) = (stops[x - 1], stops[x], stops[x + 1]);
        let left_d = hint.at - left.at;
        let right_d = right.at - hint.at;
        if near(left_d, right_d) {
            stops.remove(x);
            continue;
        }
        if near(left_d, 0.0) {
            stops[x].color = right.color;
            x += 1;
            continue;
        }
        if near(right_d, 0.0) {
            stops[x].color = left.color;
            x += 1;
            continue;
        }
        let left_c = left.color.unwrap_or(Color::TRANSPARENT);
        let right_c = right.color.unwrap_or(Color::TRANSPARENT);
        let total = right.at - left.at;
        // The weight of a point is its fraction of the way across, raised
        // to a power that makes the hint's own point weigh one half.
        let exponent = 0.5_f32.ln() / (left_d / total).ln();
        let expanded = hint_positions(left.at, hint.at, right.at).map(|at| {
            let weight = ((at - left.at) / total).powf(exponent);
            Fixed {
                color: Some(mix(left_c, right_c, weight)),
                at,
            }
        });
        stops.splice(x..=x, expanded);
        x += expanded.len();
    }
    stops
}

/// The nine positions a transition hint expands to: seven on the longer
/// side of the hint and two on the shorter, as iOS samples them.
fn hint_positions(left: f32, hint: f32, right: f32) -> [f32; 9] {
    let (left_d, right_d) = (hint - left, right - hint);
    let mut out = [0.0; 9];
    if left_d > right_d {
        for (y, slot) in out.iter_mut().take(7).enumerate() {
            *slot = left + left_d * (7.0 + y as f32) / 13.0;
        }
        out[7] = hint + right_d / 3.0;
        out[8] = hint + right_d * 2.0 / 3.0;
    } else {
        out[0] = left + left_d / 3.0;
        out[1] = left + left_d * 2.0 / 3.0;
        for (y, slot) in out[2..].iter_mut().enumerate() {
            *slot = hint + right_d * y as f32 / 13.0;
        }
    }
    out
}

/// Straight-alpha, channel-wise mix (as iOS mixes hint colors).
fn mix(a: Color, b: Color, t: f32) -> Color {
    Color(std::array::from_fn(|i| a.0[i] + (b.0[i] - a.0[i]) * t))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0e-6
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color([1.0, 0.0, 0.0, 1.0]);
    const BLUE: Color = Color([0.0, 0.0, 1.0, 1.0]);

    fn stop(color: Color, position: Option<MutLength>) -> MutStop {
        MutStop {
            color: Some(color),
            position,
        }
    }

    fn hint(position: MutLength) -> MutStop {
        MutStop {
            color: None,
            position: Some(position),
        }
    }

    fn approx(a: f32, b: f32) -> bool {
        (a - b).abs() < 1.0e-4
    }

    fn approx4(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(&b).all(|(x, y)| approx(*x, *y))
    }

    /// The line parameter the shader computes at `p` for a linear layer.
    fn linear_t(geom: [f32; 4], p: [f32; 2]) -> f32 {
        (p[0] - geom[0]) * geom[2] + (p[1] - geom[1]) * geom[3]
    }

    fn linear(direction: MutDirection, stops: Vec<MutStop>) -> MutGradient {
        MutGradient::Linear { direction, stops }
    }

    fn resolved(
        gradient: &MutGradient,
        size: [f32; 2],
    ) -> (GpuGradientLayer, Vec<GpuGradientStop>) {
        resolve(gradient, size).expect("a layer with stops resolves")
    }

    #[test]
    fn to_bottom_runs_from_the_top_edge_to_the_bottom_edge() {
        let g = linear(
            MutDirection::Angle(180.0),
            vec![stop(RED, None), stop(BLUE, None)],
        );
        let (layer, _) = resolved(&g, [100.0, 50.0]);
        // Start at the top middle, 50px tall, so the step is 1/50 down.
        assert!(
            approx4(layer.geom, [50.0, 0.0, 0.0, 0.02]),
            "{:?}",
            layer.geom
        );
    }

    #[test]
    fn to_right_runs_from_the_left_edge_to_the_right_edge() {
        let g = linear(
            MutDirection::Angle(90.0),
            vec![stop(RED, None), stop(BLUE, None)],
        );
        let (layer, _) = resolved(&g, [100.0, 50.0]);
        assert!(
            approx4(layer.geom, [0.0, 25.0, 0.01, 0.0]),
            "{:?}",
            layer.geom
        );
    }

    #[test]
    fn to_top_right_keeps_the_other_two_corners_on_the_fifty_percent_line() {
        let g = linear(
            MutDirection::ToTopRight,
            vec![stop(RED, None), stop(BLUE, None)],
        );
        let (layer, _) = resolved(&g, [200.0, 100.0]);
        let t = |p| linear_t(layer.geom, p);
        assert!(
            approx(t([200.0, 0.0]), 1.0),
            "top right corner: {}",
            t([200.0, 0.0])
        );
        assert!(
            approx(t([0.0, 100.0]), 0.0),
            "bottom left corner: {}",
            t([0.0, 100.0])
        );
        assert!(
            approx(t([0.0, 0.0]), 0.5),
            "top left corner: {}",
            t([0.0, 0.0])
        );
        assert!(
            approx(t([200.0, 100.0]), 0.5),
            "bottom right corner: {}",
            t([200.0, 100.0])
        );
    }

    #[test]
    fn a_square_corner_runs_at_forty_five_degrees() {
        // On a square "to top right" is 45 degrees: up and to the right.
        let (start, end) = line_points(MutDirection::ToTopRight, [100.0, 100.0]);
        let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
        let len = (dx * dx + dy * dy).sqrt();
        assert!(approx(dx / len, 0.5_f32.sqrt()), "{dx} {dy}");
        assert!(approx(dy / len, -0.5_f32.sqrt()), "{dx} {dy}");
    }

    #[test]
    fn stops_without_positions_are_spread_evenly() {
        let stops = [
            stop(RED, None),
            stop(BLUE, None),
            stop(RED, None),
            stop(BLUE, None),
        ];
        let at: Vec<f32> = fix_positions(&stops, 100.0).iter().map(|s| s.at).collect();
        assert_eq!(at, vec![0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0]);
    }

    #[test]
    fn a_position_before_its_predecessor_is_raised_to_it() {
        let stops = [
            stop(RED, Some(MutLength::Percent(60.0))),
            stop(BLUE, Some(MutLength::Percent(20.0))),
            stop(RED, Some(MutLength::Percent(90.0))),
        ];
        let at: Vec<f32> = fix_positions(&stops, 100.0).iter().map(|s| s.at).collect();
        assert!(
            approx(at[0], 0.6) && approx(at[1], 0.6) && approx(at[2], 0.9),
            "{at:?}"
        );
    }

    #[test]
    fn px_positions_are_measured_along_the_line() {
        let stops = [
            stop(RED, Some(MutLength::Px(0.0))),
            stop(BLUE, Some(MutLength::Px(50.0))),
        ];
        let at: Vec<f32> = fix_positions(&stops, 200.0).iter().map(|s| s.at).collect();
        assert_eq!(at, vec![0.0, 0.25]);
    }

    #[test]
    fn a_hint_at_the_midpoint_is_dropped() {
        let fixed = fix_positions(
            &[
                stop(RED, Some(MutLength::Percent(0.0))),
                hint(MutLength::Percent(50.0)),
                stop(BLUE, Some(MutLength::Percent(100.0))),
            ],
            100.0,
        );
        assert_eq!(expand_hints(fixed).len(), 2);
    }

    #[test]
    fn a_hint_is_the_midpoint_color_at_its_own_point() {
        let fixed = fix_positions(
            &[
                stop(RED, Some(MutLength::Percent(0.0))),
                hint(MutLength::Percent(25.0)),
                stop(BLUE, Some(MutLength::Percent(100.0))),
            ],
            100.0,
        );
        let expanded = expand_hints(fixed);
        assert_eq!(expanded.len(), 11);
        let at_hint = expanded
            .iter()
            .find(|s| approx(s.at, 0.25))
            .and_then(|s| s.color)
            .expect("a stop at the hint's position");
        // Halfway between red and blue, which the hint's weight asks for.
        assert!(approx4(at_hint.0, [0.5, 0.0, 0.5, 1.0]), "{:?}", at_hint.0);
    }

    #[test]
    fn expanded_hint_positions_never_decrease() {
        let positions = hint_positions(0.0, 0.7, 1.0);
        assert!(positions.windows(2).all(|w| w[0] <= w[1]), "{positions:?}");
    }

    #[test]
    fn a_stop_is_premultiplied() {
        let half_red = Color([1.0, 0.0, 0.0, 0.5]);
        let g = linear(
            MutDirection::Angle(180.0),
            vec![stop(half_red, None), stop(BLUE, None)],
        );
        let (_, stops) = resolve(&g, [10.0, 10.0]).expect("resolves");
        assert!(
            approx4(stops[0].color, [0.5, 0.0, 0.0, 0.5]),
            "{:?}",
            stops[0].color
        );
    }

    #[test]
    fn a_layer_without_stops_paints_nothing() {
        let g = linear(MutDirection::Angle(180.0), Vec::new());
        assert!(resolve(&g, [10.0, 10.0]).is_none());
    }

    #[test]
    fn a_zero_size_box_gives_finite_geometry() {
        let g = linear(
            MutDirection::ToTopRight,
            vec![stop(RED, None), stop(BLUE, None)],
        );
        let (layer, stops) = resolved(&g, [0.0, 0.0]);
        assert!(layer.geom.iter().all(|v| v.is_finite()));
        assert!(stops.iter().all(|s| s.position.is_finite()));
        let radial = MutGradient::Radial {
            circle: false,
            size: MutRadialSize::FarthestCorner,
            position: MutRadialPosition::default(),
            stops: vec![stop(RED, None), stop(BLUE, None)],
        };
        let (layer, _) = resolved(&radial, [0.0, 0.0]);
        assert!(layer.geom.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn circle_farthest_corner_reaches_the_corner() {
        let (center, radii) = radial_shape(
            true,
            MutRadialSize::FarthestCorner,
            MutRadialPosition::default(),
            [100.0, 100.0],
        );
        assert_eq!(center, [50.0, 50.0]);
        assert!(approx(radii[0], 50.0 * 2.0_f32.sqrt()), "{radii:?}");
        assert!(approx(radii[0], radii[1]));
    }

    #[test]
    fn ellipse_closest_side_reaches_the_nearest_sides() {
        let (_, radii) = radial_shape(
            false,
            MutRadialSize::ClosestSide,
            MutRadialPosition::default(),
            [200.0, 100.0],
        );
        assert_eq!(radii, [100.0, 50.0]);
    }

    #[test]
    fn ellipse_farthest_corner_keeps_the_side_aspect_ratio() {
        let (_, radii) = radial_shape(
            false,
            MutRadialSize::FarthestCorner,
            MutRadialPosition::default(),
            [200.0, 100.0],
        );
        // The farthest sides are 100 and 50: the ratio is 2 and the corner
        // sits on the ellipse that passes through it.
        assert!(approx(radii[0] / radii[1], 2.0), "{radii:?}");
        let (dx, dy) = (100.0 / radii[0], 50.0 / radii[1]);
        assert!(approx(dx * dx + dy * dy, 1.0), "{radii:?}");
    }

    #[test]
    fn explicit_radii_resolve_percent_against_their_side() {
        let (_, radii) = radial_shape(
            false,
            MutRadialSize::Explicit(MutLength::Percent(50.0), MutLength::Px(20.0)),
            MutRadialPosition::default(),
            [200.0, 100.0],
        );
        assert_eq!(radii, [100.0, 20.0]);
    }

    #[test]
    fn position_sides_place_the_center() {
        let position = MutRadialPosition {
            left: Some(MutLength::Px(10.0)),
            bottom: Some(MutLength::Px(20.0)),
            ..MutRadialPosition::default()
        };
        let (center, _) = radial_shape(false, MutRadialSize::ClosestSide, position, [200.0, 100.0]);
        assert_eq!(center, [10.0, 80.0]);
    }

    #[test]
    fn add_gradients_packs_layers_and_their_stops_in_order() {
        let mut list = PaintList::default();
        assert_eq!(list.add_gradients(&[], [10.0, 10.0]), GradientRef::NONE);
        let layers = [
            linear(
                MutDirection::Angle(180.0),
                vec![stop(RED, None), stop(BLUE, None)],
            ),
            MutGradient::Radial {
                circle: true,
                size: MutRadialSize::ClosestSide,
                position: MutRadialPosition::default(),
                stops: vec![stop(BLUE, None), stop(RED, None), stop(BLUE, None)],
            },
        ];
        let made = list.add_gradients(&layers, [10.0, 10.0]);
        assert_eq!((made.first, made.count), (0, 2));
        assert_eq!(list.gradients[0].first, 0);
        assert_eq!(list.gradients[0].count, 2);
        assert_eq!(list.gradients[1].first, 2);
        assert_eq!(list.gradients[1].count, 3);
        assert_eq!(list.gradients[1].radial, 1);
        assert_eq!(list.gradient_stops.len(), 5);
    }
}
