// Glyphs from the atlas (bind group 1): shapes, tinted with the text's
// color, and color glyphs (emoji) as they are.

@group(1) @binding(0) var shapes: texture_2d<f32>;
@group(1) @binding(1) var colors: texture_2d<f32>;
@group(1) @binding(2) var samp: sampler;

struct Instance {
    @location(0) rect: vec4f,          // x, y, w, h
    @location(1) uv: vec4f,            // x, y, w, h in atlas pixels
    @location(2) color: vec4f,         // straight alpha
    @location(3) clip: vec4f,
    @location(4) flags: vec2u,         // 1 = color glyph, clip shape
    @location(5) xf_t: vec2f,          // affine translation
    @location(6) xf: vec4f,            // affine linear part (a, b, c, d)
};

struct VsOut {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) color: vec4f,
    @location(2) @interpolate(flat) clip: vec4f,
    @location(3) @interpolate(flat) flags: vec2u,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u));
    let size = select(textureDimensions(shapes), textureDimensions(colors), inst.flags.x == 1u);
    var out: VsOut;
    out.position = project(inst.rect.xy + corner * inst.rect.zw, inst.xf, inst.xf_t);
    out.uv = (inst.uv.xy + corner * inst.uv.zw) / vec2f(size);
    out.color = inst.color;
    out.clip = inst.clip;
    out.flags = inst.flags;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4f {
    let clip = clip_coverage(in.position.xy, in.clip, in.flags.y);
    if (clip <= 0.0) {
        discard;
    }
    if (in.flags.x == 1u) {
        let c = textureSampleLevel(colors, samp, in.uv, 0.0);
        return vec4f(c.rgb, c.a * in.color.a * clip);
    }
    let shape = textureSampleLevel(shapes, samp, in.uv, 0.0).r;
    return vec4f(in.color.rgb, in.color.a * shape * clip);
}
