struct Frame {
    size: vec2f, scale: f32, time: f32,
    // bass, mid, high, kick
    audio: vec4f,
    pal: array<vec4f, 4>,
    bg: vec4f,
    ink: vec4f,
    accent: vec4f,
    // now-playing openness, light-skin flag, history head (0..1), hero mix
    misc: vec4f,
    // ambient strength, grain, motion clock, level
    amb: vec4f,
    // scene, colour source, unused, unused
    opt: vec4f,
    // rounded window shape: rect in logical px
    mask: vec4f,
    // radius, on, square top, opacity
    mask2: vec4f,
};
@group(0) @binding(0) var<uniform> F: Frame;
@group(0) @binding(1) var smp: sampler;

fn hash21(p: vec2f) -> f32 {
    var q = fract(p * vec2f(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}
fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(mix(hash21(i), hash21(i + vec2f(1.0, 0.0)), u.x), mix(hash21(i + vec2f(0.0, 1.0)), hash21(i + vec2f(1.0, 1.0)), u.x), u.y);
}
fn fbm(p0: vec2f) -> f32 {
    var p = p0;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < 4; i++) {
        s += a * noise(p);
        p = mat2x2f(1.6, 1.2, -1.2, 1.6) * p + 17.0;
        a *= 0.5;
    }
    return s;
}
