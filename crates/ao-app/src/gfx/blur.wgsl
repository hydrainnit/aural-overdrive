@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}
@fragment fn down(v: V) -> @location(0) vec4f {
    let h = 1.0 / vec2f(textureDimensions(src));
    var c = textureSampleLevel(src, smp, v.uv, 0.0) * 4.0;
    c += textureSampleLevel(src, smp, v.uv + h * vec2f(1.0, 1.0), 0.0) + textureSampleLevel(src, smp, v.uv + h * vec2f(-1.0, 1.0), 0.0);
    c += textureSampleLevel(src, smp, v.uv + h * vec2f(1.0, -1.0), 0.0) + textureSampleLevel(src, smp, v.uv + h * vec2f(-1.0, -1.0), 0.0);
    return c / 8.0;
}
@fragment fn up(v: V) -> @location(0) vec4f {
    let h = 0.5 / vec2f(textureDimensions(src));
    var c = textureSampleLevel(src, smp, v.uv + h * vec2f(-2.0, 0.0), 0.0) + textureSampleLevel(src, smp, v.uv + h * vec2f(2.0, 0.0), 0.0);
    c += textureSampleLevel(src, smp, v.uv + h * vec2f(0.0, -2.0), 0.0) + textureSampleLevel(src, smp, v.uv + h * vec2f(0.0, 2.0), 0.0);
    c += 2.0 * (textureSampleLevel(src, smp, v.uv + h * vec2f(-1.0, 1.0), 0.0) + textureSampleLevel(src, smp, v.uv + h * vec2f(1.0, 1.0), 0.0));
    c += 2.0 * (textureSampleLevel(src, smp, v.uv + h * vec2f(-1.0, -1.0), 0.0) + textureSampleLevel(src, smp, v.uv + h * vec2f(1.0, -1.0), 0.0));
    return c / 12.0;
}
@fragment fn copy(v: V) -> @location(0) vec4f { return textureSampleLevel(src, smp, v.uv, 0.0); }
