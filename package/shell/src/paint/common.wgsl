// What every paint shader shares, put in front of each by
// `frame::shader`: the frame's globals, the clip shapes, and the rounded
// box they are all made of. Positions are in physical pixels.

// What the pass draws into. A group is drawn into a texture of its own,
// which holds the part of the surface that starts at `origin`.
struct Globals {
    viewport: vec2f,   // the target's size
    origin: vec2f,     // the surface's position of the target's top left
};

// A clip the plain rect of a primitive cannot say: rounded, or turned by a
// transform. The primitives name the innermost; `parent` leads outwards.
struct Clip {
    inverse: vec4f,    // screen to the clip's own frame: linear part
    offset: vec2f,     // and translation
    scale: f32,        // screen pixels per unit of that frame
    parent: u32,       // 0 = none
    rect: vec4f,
    radius: vec4f,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var<storage, read> clips: array<Clip>;

// Clip space position, in the target, of a point under a primitive's affine.
fn project(p: vec2f, xf: vec4f, xf_t: vec2f) -> vec4f {
    let pos = mat2x2f(xf.xy, xf.zw) * p + xf_t - globals.origin;
    return vec4f(
        pos.x / globals.viewport.x * 2.0 - 1.0,
        1.0 - pos.y / globals.viewport.y * 2.0,
        0.0,
        1.0,
    );
}

// Screen pixels per unit of a primitive's frame.
fn pixel_scale(xf: vec4f) -> f32 {
    return max(sqrt(abs(xf.x * xf.w - xf.y * xf.z)), 0.001);
}

// The radius of the corner in a point's quadrant: tl, tr, br, bl.
fn corner_radius(p: vec2f, r: vec4f) -> f32 {
    let left_right = select(r.xw, r.yz, p.x > 0.0);
    return select(left_right.x, left_right.y, p.y > 0.0);
}

// Signed distance from `p`, relative to the center, to a rounded box.
fn sd_rounded_box(p: vec2f, half_size: vec2f, radius: vec4f) -> f32 {
    let r = corner_radius(p, radius);
    let q = abs(p) - half_size + vec2f(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2f(0.0))) - r;
}

// How much of a pixel lies inside an edge `d` pixels away.
fn coverage(d: f32) -> f32 {
    return clamp(0.5 - d, 0.0, 1.0);
}

// How much of the pixel at `at` (on the surface) the clip shapes leave.
fn clip_shape_coverage(at: vec2f, shape: u32) -> f32 {
    var left = 1.0;
    var i = shape;
    while (i != 0u) {
        let clip = clips[i];
        let p = mat2x2f(clip.inverse.xy, clip.inverse.zw) * at + clip.offset;
        let half_size = clip.rect.zw * 0.5;
        let d = sd_rounded_box(p - clip.rect.xy - half_size, half_size, clip.radius);
        left = min(left, coverage(d * clip.scale));
        i = clip.parent;
    }
    return left;
}

// How much of the pixel at `target_at` the inherited clip leaves. Clips are
// on the surface, the pixel is in the target.
fn clip_coverage(target_at: vec2f, rect: vec4f, shape: u32) -> f32 {
    let at = target_at + globals.origin;
    if (any(at < rect.xy) || any(at > rect.xy + rect.zw)) {
        return 0.0;
    }
    return clip_shape_coverage(at, shape);
}

// An 0xAARRGGBB color, with straight alpha.
fn unpack_argb(argb: u32) -> vec4f {
    return unpack4x8unorm(argb).zyxw;
}
