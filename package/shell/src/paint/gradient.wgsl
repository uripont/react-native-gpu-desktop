// Background gradients, painted over a box's color in `quad.wgsl`. The stops
// are premultiplied, as CSS and iOS blend them. Points are in device px from
// the box's top-left corner.

struct GradientLayer {
    radial: u32,       // 0 = linear, 1 = radial
    first: u32,        // its stops in `gradient_stops`
    count: u32,
    _pad: u32,
    // Linear: the start point and the step, so that t = dot(p - start, step).
    // Radial: the center and the inverse radii, so that t = |(p - center) * inverse|.
    geom: vec4f,
};

struct GradientStop {
    position: f32,     // along the line, where t = 1 is the end
    color: vec4f,      // premultiplied
};

@group(0) @binding(2) var<storage, read> gradient_layers: array<GradientLayer>;
@group(0) @binding(3) var<storage, read> gradient_stops: array<GradientStop>;

// One layer's premultiplied color at `p`. Outside its stops, it holds
// the nearest stop's color.
fn gradient_color(layer: GradientLayer, p: vec2f) -> vec4f {
    var t: f32;
    if (layer.radial == 1u) {
        t = length((p - layer.geom.xy) * layer.geom.zw);
    } else {
        t = dot(p - layer.geom.xy, layer.geom.zw);
    }
    let first = gradient_stops[layer.first];
    let last_index = layer.first + layer.count - 1u;
    let last = gradient_stops[last_index];
    if (t <= first.position) {
        return first.color;
    }
    if (t >= last.position) {
        return last.color;
    }
    // Positions never decrease, so the first stop past `t` ends its span.
    for (var i = layer.first; i < last_index; i++) {
        let a = gradient_stops[i];
        let b = gradient_stops[i + 1u];
        if (t <= b.position) {
            let span = b.position - a.position;
            let k = select((t - a.position) / span, 1.0, span <= 0.0);
            return mix(a.color, b.color, k);
        }
    }
    return last.color;
}

// `base` (straight alpha) with the quad's layers painted over it.
// `layers` is the quad's range in `gradient_layers`, and the first layer is
// on top.
fn paint_gradients(base: vec4f, layers: vec2u, p: vec2f) -> vec4f {
    var acc = vec4f(base.rgb * base.a, base.a);
    // The bottom layer goes down first, so each one lands over the rest.
    var i = layers.x + layers.y;
    while (i > layers.x) {
        i -= 1u;
        let src = gradient_color(gradient_layers[i], p);
        acc = src + acc * (1.0 - src.a);
    }
    if (acc.a <= 0.0) {
        return vec4f(0.0);
    }
    return vec4f(acc.rgb / acc.a, acc.a);
}
