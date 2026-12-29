// Rounded boxes with borders and drop shadows, drawn as instanced triangle
// strips with an SDF in the fragment shader. Colors have straight alpha. The
// node's opacity scales the alpha of the finished quad, border over
// background.
//
// Three entry-point pairs share this source: `vs_plain`/`fs_plain` handle
// fills, rounded corners, clips, opacity and solid borders;
// `vs_shadow`/`fs_shadow` draw shadows; `vs_main`/`fs_main` add gradients and
// dashed or dotted borders to what plain does.

struct Instance {
    @location(0) rect: vec4f,          // x, y, w, h
    @location(1) radius: vec4f,        // tl, tr, br, bl
    @location(2) bg: vec4f,
    @location(3) border_widths: vec4f, // top, right, bottom, left
    @location(4) border_colors: vec4u, // the same, as 0xAARRGGBB
    @location(5) clip: vec4f,
    @location(6) shadow: vec2f,        // sigma (0 = not a shadow), reach
    @location(7) flags: vec2u,         // border style, clip shape
    @location(8) xf_t: vec2f,          // affine translation
    @location(9) xf: vec4f,            // affine linear part (a, b, c, d)
    @location(10) gradient: vec2u,     // first layer, layer count (0 = none)
    @location(11) opacity: f32,
};

// `PlainVsOut.flags.y` bits: 0 means no radius, border, or clip shape.
const PLAIN_RADIUS = 1u;
const PLAIN_BORDER = 2u;
const PLAIN_CLIP_SHAPE = 4u;

struct PlainVsOut {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,         // from the rect's center
    @location(1) @interpolate(flat) box_info: vec4f, // half_size.xy, scale, opacity
    @location(2) @interpolate(flat) radius: vec4f,
    @location(3) @interpolate(flat) bg: vec4f,
    @location(4) @interpolate(flat) border_widths: vec4f,
    @location(5) @interpolate(flat) border_colors: vec4u,
    @location(6) @interpolate(flat) clip: vec4f,
    @location(7) @interpolate(flat) flags: vec2u,    // clip shape, PLAIN_* bits
};

struct ShadowVsOut {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,         // from the rect's center
    @location(1) @interpolate(flat) box_info: vec4f, // unpadded half_size.xy, sigma, opacity
    @location(2) @interpolate(flat) radius: vec4f,
    @location(3) @interpolate(flat) color: vec4f,
    @location(4) @interpolate(flat) clip: vec4f,
    @location(5) @interpolate(flat) clip_shape: u32,
};

struct VsOut {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,         // from the rect's center
    @location(1) @interpolate(flat) half_size: vec2f,
    @location(2) @interpolate(flat) radius: vec4f,
    @location(3) @interpolate(flat) bg: vec4f,
    @location(4) @interpolate(flat) border_widths: vec4f,
    @location(5) @interpolate(flat) border_colors: vec4u,
    @location(6) @interpolate(flat) clip: vec4f,
    @location(7) @interpolate(flat) flags: vec2u,
    @location(8) @interpolate(flat) scale: f32,
    @location(9) @interpolate(flat) gradient: vec2u,
    @location(10) @interpolate(flat) opacity: f32,
};

@vertex
fn vs_plain(@builtin(vertex_index) vi: u32, inst: Instance) -> PlainVsOut {
    // 0..3 -> unit quad corners (triangle strip)
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u)) - vec2f(0.5);
    let scale = pixel_scale(inst.xf);
    let half_size = inst.rect.zw * 0.5;
    // One pixel more on every side, so an edge between pixels fades out in
    // the pixel it is in.
    let local = corner * (inst.rect.zw + vec2f(2.0 / scale));
    var bits = 0u;
    if (any(inst.radius != vec4f(0.0))) {
        bits |= PLAIN_RADIUS;
    }
    if (any(inst.border_widths > vec4f(0.0))) {
        bits |= PLAIN_BORDER;
    }
    if (inst.flags.y != 0u) {
        bits |= PLAIN_CLIP_SHAPE;
    }
    var out: PlainVsOut;
    // The SDF works in the untransformed frame (interpolation is
    // affine-invariant).
    out.position = project(inst.rect.xy + half_size + local, inst.xf, inst.xf_t);
    out.local = local;
    out.box_info = vec4f(half_size, scale, inst.opacity);
    out.radius = inst.radius;
    out.bg = inst.bg;
    out.border_widths = inst.border_widths;
    out.border_colors = inst.border_colors;
    out.clip = inst.clip;
    out.flags = vec2u(inst.flags.y, bits);
    return out;
}

@vertex
fn vs_shadow(@builtin(vertex_index) vi: u32, inst: Instance) -> ShadowVsOut {
    // As in `vs_plain`.
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u)) - vec2f(0.5);
    let half_size = inst.rect.zw * 0.5;
    let local = corner * (inst.rect.zw + vec2f(2.0 / pixel_scale(inst.xf)));
    var out: ShadowVsOut;
    out.position = project(inst.rect.xy + half_size + local, inst.xf, inst.xf_t);
    out.local = local;
    // The rect is the shadow box padded by the blur's reach.
    out.box_info = vec4f(half_size - vec2f(inst.shadow.y), inst.shadow.x, inst.opacity);
    out.radius = inst.radius;
    out.color = inst.bg;
    out.clip = inst.clip;
    out.clip_shape = inst.flags.y;
    return out;
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    // 0..3 -> unit quad corners (triangle strip)
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u)) - vec2f(0.5);
    let scale = pixel_scale(inst.xf);
    // One pixel more on every side, so an edge between pixels fades out in
    // the pixel it is in.
    let local = corner * (inst.rect.zw + vec2f(2.0 / scale));
    var out: VsOut;
    // The SDF works in the untransformed frame (interpolation is
    // affine-invariant).
    out.half_size = inst.rect.zw * 0.5;
    out.position = project(inst.rect.xy + out.half_size + local, inst.xf, inst.xf_t);
    out.local = local;
    out.radius = inst.radius;
    out.bg = inst.bg;
    out.border_widths = inst.border_widths;
    out.border_colors = inst.border_colors;
    out.clip = inst.clip;
    out.flags = inst.flags;
    out.scale = scale;
    out.gradient = inst.gradient;
    out.opacity = inst.opacity;
    return out;
}

// Signed distance to the border's inner edge. Its corners are ellipses
// where the two widths that meet differ.
fn sd_inner_edge(p: vec2f, half_size: vec2f, radius: vec4f, widths: vec4f) -> f32 {
    let width = vec2f(
        select(widths.w, widths.y, p.x > 0.0),
        select(widths.x, widths.z, p.y > 0.0),
    );
    let edge = half_size - width;
    let r = max(vec2f(corner_radius(p, radius)) - width, vec2f(0.0));
    let q = abs(p) - edge + r;
    if (all(q > vec2f(0.0)) && all(r > vec2f(0.0))) {
        let k = length(q / r);
        return (k - 1.0) * k / max(length(q / (r * r)), 0.0001);
    }
    let outside = abs(p) - edge;
    return max(outside.x, outside.y);
}

// Straight-alpha `top` over `bottom`.
fn over(top: vec4f, bottom: vec4f) -> vec4f {
    let alpha = top.a + bottom.a * (1.0 - top.a);
    let rgb = top.rgb * top.a + bottom.rgb * bottom.a * (1.0 - top.a);
    return vec4f(rgb / max(alpha, 0.0001), alpha);
}

const DASHED = 1u;
const DOTTED = 2u;

// How far along the border's center line `p` is, clockwise from the top
// left corner, how long the line is, and how far `p` is from it.
fn along_border(p: vec2f, half_size: vec2f, radius: vec4f, widths: vec4f) -> vec3f {
    let quarter = 1.5707964;
    // The center line, as the edges of a box and its corners.
    let lo = -half_size + widths.wx * 0.5;
    let hi = half_size - widths.yz * 0.5;
    let mean = (widths + widths.wxyz) * 0.25;
    let r = max(radius - mean, vec4f(0.0));
    let arcs = r * quarter;
    let top = hi.x - lo.x - r.x - r.y;
    let right = hi.y - lo.y - r.y - r.z;
    let bottom = hi.x - lo.x - r.z - r.w;
    let left = hi.y - lo.y - r.w - r.x;
    // Where each side starts, after the corner before it.
    let start_right = top + arcs.y;
    let start_bottom = start_right + right + arcs.z;
    let start_left = start_bottom + bottom + arcs.w;
    let total = start_left + left + arcs.x;

    let c = corner_radius(p, r);
    let center = select(lo + vec2f(c), hi - vec2f(c), p > vec2f(0.0));
    let q = p - center;
    if (c > 0.0 && all(q * sign(p) > vec2f(0.0))) {
        let off = length(q) - c;
        let a = abs(q);
        // The angle from the corner's own start, clockwise.
        if (p.x > 0.0 && p.y < 0.0) {
            return vec3f(top + atan2(a.x, a.y) * c, total, off);
        }
        if (p.x > 0.0) {
            return vec3f(start_right + right + atan2(a.y, a.x) * c, total, off);
        }
        if (p.y > 0.0) {
            return vec3f(start_bottom + bottom + atan2(a.x, a.y) * c, total, off);
        }
        return vec3f(start_left + left + atan2(a.y, a.x) * c, total, off);
    }
    // The nearest side that has a width.
    let away = vec4f(p.y - lo.y, hi.x - p.x, hi.y - p.y, p.x - lo.x);
    let far = select(abs(away), vec4f(1.0e9), widths <= vec4f(0.0));
    let nearest = min(min(far.x, far.y), min(far.z, far.w));
    if (nearest == far.x) {
        return vec3f(p.x - lo.x - r.x, total, away.x);
    }
    if (nearest == far.y) {
        return vec3f(start_right + p.y - lo.y - r.y, total, away.y);
    }
    if (nearest == far.z) {
        return vec3f(start_bottom + hi.x - p.x - r.z, total, away.z);
    }
    return vec3f(start_left + hi.y - p.y - r.w, total, away.w);
}

// The share of the pixel that a dash or a dot covers.
fn dash_coverage(p: vec2f, in: VsOut) -> f32 {
    let widths = in.border_widths;
    let width = max(max(widths.x, widths.y), max(widths.z, widths.w));
    let at = along_border(p, in.half_size, in.radius, widths);
    // A box no larger than its border has no line to break up.
    if (at.y <= 0.0) {
        return 1.0;
    }
    let dotted = in.flags.x == DOTTED;
    // As on iOS: dashes three widths long, and as much between them. The
    // period is stretched so that they meet where the line closes.
    let wanted = select(6.0, 2.0, dotted) * width;
    let period = at.y / max(round(at.y / wanted), 1.0);
    let from_middle = (fract(at.x / period) - 0.5) * period;
    if (dotted) {
        return coverage((length(vec2f(from_middle, at.z)) - width * 0.5) * in.scale);
    }
    return coverage((abs(from_middle) - period * 0.25) * in.scale);
}

// The border's color at `p`: sides meet on the line from the outer corner
// to the inner one.
fn border_color(p: vec2f, gap: vec2f, w: vec4f, colors: vec4u, scale: f32) -> vec4f {
    let far = 1.0e9;
    // How far into each side's width the point is; a side without one
    // never owns it.
    let top = select((p.y + gap.y) / w.x, far, w.x <= 0.0);
    let right = select((gap.x - p.x) / w.y, far, w.y <= 0.0);
    let bottom = select((gap.y - p.y) / w.z, far, w.z <= 0.0);
    let left = select((p.x + gap.x) / w.w, far, w.w <= 0.0);
    let row_argb = select(colors.z, colors.x, top <= bottom);
    let column_argb = select(colors.y, colors.w, left <= right);
    let row_depth = min(top, bottom);
    let column_depth = min(left, right);
    if (row_depth >= far || column_depth >= far) {
        return unpack_argb(select(row_argb, column_argb, row_depth >= far));
    }
    let row = unpack_argb(row_argb);
    let column = unpack_argb(column_argb);
    let row_width = select(w.z, w.x, top <= bottom);
    let column_width = select(w.y, w.w, left <= right);
    let slope = length(vec2f(1.0 / row_width, 1.0 / column_width));
    let row_share = coverage((row_depth - column_depth) / slope * scale);
    // Mixed by alpha, so a transparent side adds no color of its own.
    let alpha = mix(column.a, row.a, row_share);
    let rgb = mix(column.rgb * column.a, row.rgb * row.a, row_share);
    return vec4f(rgb / max(alpha, 0.0001), alpha);
}

@fragment
fn fs_plain(in: PlainVsOut) -> @location(0) vec4f {
    let at = in.position.xy + globals.origin;
    if (any(at < in.clip.xy) || any(at > in.clip.xy + in.clip.zw)) {
        discard;
    }
    let half_size = in.box_info.xy;
    let scale = in.box_info.z;
    let opacity = in.box_info.w;
    if (in.flags.y == 0u) {
        let q = abs(in.local) - half_size;
        let edge = max(q.x, q.y);
        if (edge * scale <= -0.5) {
            return vec4f(in.bg.rgb, in.bg.a * opacity);
        }
        let d = min(edge, 0.0) + length(max(q, vec2f(0.0)));
        return vec4f(in.bg.rgb, in.bg.a * coverage(d * scale) * opacity);
    }
    let clip = clip_shape_coverage(at, in.flags.x);
    if (clip <= 0.0) {
        discard;
    }
    let outer = coverage(sd_rounded_box(in.local, half_size, in.radius) * scale);
    var color = in.bg;
    if ((in.flags.y & PLAIN_BORDER) != 0u) {
        // Past the box on a side without a border, whose own soft edge would
        // otherwise show a faint one.
        let widths = select(in.border_widths, vec4f(-1.0 / scale), in.border_widths <= vec4f(0.0));
        let inner = sd_inner_edge(in.local, half_size, in.radius, widths);
        var border = border_color(in.local, half_size, in.border_widths, in.border_colors, scale);
        border.a *= 1.0 - coverage(inner * scale);
        // The background runs under the border.
        color = over(border, color);
    }
    return vec4f(color.rgb, color.a * outer * clip * opacity);
}

// Coverage falls off with the distance to the unpadded box, a smooth
// approximation of a Gaussian blur.
@fragment
fn fs_shadow(in: ShadowVsOut) -> @location(0) vec4f {
    let clip = clip_coverage(in.position.xy, in.clip, in.clip_shape);
    if (clip <= 0.0) {
        discard;
    }
    let sigma = in.box_info.z;
    let d = sd_rounded_box(in.local, in.box_info.xy, in.radius);
    let cov = 1.0 - smoothstep(-1.5 * sigma, 1.5 * sigma, d);
    return vec4f(in.color.rgb, in.color.a * cov * clip * in.box_info.w);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4f {
    let clip = clip_coverage(in.position.xy, in.clip, in.flags.y);
    if (clip <= 0.0) {
        discard;
    }
    let outer = coverage(sd_rounded_box(in.local, in.half_size, in.radius) * in.scale);
    var color = in.bg;
    if (in.gradient.y > 0u) {
        color = paint_gradients(color, in.gradient, in.local + in.half_size);
    }
    if (any(in.border_widths > vec4f(0.0))) {
        // Past the box on a side without a border, whose own soft edge would
        // otherwise show a faint one.
        let widths = select(in.border_widths, vec4f(-1.0 / in.scale), in.border_widths <= vec4f(0.0));
        let inner = sd_inner_edge(in.local, in.half_size, in.radius, widths);
        var border = border_color(in.local, in.half_size, in.border_widths, in.border_colors, in.scale);
        border.a *= 1.0 - coverage(inner * in.scale);
        if (in.flags.x != 0u) {
            border.a *= dash_coverage(in.local, in);
        }
        // The background runs under the border.
        color = over(border, color);
    }
    return vec4f(color.rgb, color.a * outer * clip * in.opacity);
}
