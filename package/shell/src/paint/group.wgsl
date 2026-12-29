// A group, drawn into its place on a sheet, laid over what is around it.
// The sheet holds premultiplied colors (see `groups.rs`), at one texel per
// pixel of the surface it stands for, so each pixel is read as it is and
// scaled by the group's opacity.

@group(1) @binding(0) var group: texture_2d<f32>;

struct Instance {
    @location(0) rect: vec4f,          // where it lands on the surface, in pixels
    @location(1) at: vec2f,            // where its top left is in the sheet
    @location(2) opacity: f32,
};

struct VsOut {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) shift: vec2f, // from the surface to the sheet
    @location(1) @interpolate(flat) opacity: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: Instance) -> VsOut {
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u));
    var out: VsOut;
    out.position = project(
        inst.rect.xy + corner * inst.rect.zw,
        vec4f(1.0, 0.0, 0.0, 1.0),
        vec2f(0.0),
    );
    out.shift = inst.at - inst.rect.xy;
    out.opacity = inst.opacity;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4f {
    let at = vec2i(floor(in.position.xy + globals.origin + in.shift));
    return textureLoad(group, at, 0) * in.opacity;
}
