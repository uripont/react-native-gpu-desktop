// Textured image quads: one instanced strip per image, sampled from its
// own texture (bind group 1), rounded by the same SDF as the quads.

@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;

struct Instance {
    @location(0) rect: vec4f,          // where the pixels go: x, y, w, h
    @location(1) frame: vec4f,         // the view's box, which has the radii
    @location(2) radius: vec4f,        // tl, tr, br, bl
    @location(3) uv: vec4f,            // origin.xy, size.zw (may tile >1)
    @location(4) tint: vec4f,          // a = 0: untinted
    @location(5) clip: vec4f,
    @location(6) opacity: f32,
    @location(7) clip_shape: u32,
    @location(8) xf_t: vec2f,          // affine translation
    @location(9) xf: vec4f,            // affine linear part (a, b, c, d)
    @location(10) linear: u32,         // 1 = the texture samples as linear light
};

struct VsOut {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,         // from the frame's center
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) half_size: vec2f,
    @location(3) @interpolate(flat) radius: vec4f,
    @location(4) @interpolate(flat) tint: vec4f,
    @location(5) @interpolate(flat) clip: vec4f,
    @location(6) @interpolate(flat) opacity: f32,
    @location(7) @interpolate(flat) clip_shape: u32,
    @location(8) @interpolate(flat) scale: f32,
    @location(9) @interpolate(flat) linear: u32,
};

fn linear_to_srgb(linear: vec3f) -> vec3f {
    let c = saturate(linear);
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u));
    let pos = inst.rect.xy + corner * inst.rect.zw;
    var out: VsOut;
    out.position = project(pos, inst.xf, inst.xf_t);
    out.half_size = inst.frame.zw * 0.5;
    out.local = pos - inst.frame.xy - out.half_size;
    out.radius = inst.radius;
    out.uv = inst.uv.xy + corner * inst.uv.zw;
    out.tint = inst.tint;
    out.opacity = inst.opacity;
    out.clip = inst.clip;
    out.clip_shape = inst.clip_shape;
    out.scale = pixel_scale(inst.xf);
    out.linear = inst.linear;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4f {
    // Half a mip level sharper than the default, which blurs an image drawn
    // a little below its size.
    var color = textureSampleBias(tex, samp, in.uv, -0.5);
    if (in.linear == 1u) {
        color = vec4f(linear_to_srgb(color.rgb), color.a);
    }
    let clip = clip_coverage(in.position.xy, in.clip, in.clip_shape);
    if (clip <= 0.0) {
        discard;
    }
    // RN tintColor semantics: recolor by the image's alpha channel.
    if (in.tint.a > 0.0) {
        color = vec4f(in.tint.rgb, color.a * in.tint.a);
    }
    let outer = coverage(sd_rounded_box(in.local, in.half_size, in.radius) * in.scale);
    return vec4f(color.rgb, color.a * in.opacity * outer * clip);
}
