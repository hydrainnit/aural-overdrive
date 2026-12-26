@group(0) @binding(2) var hero_a: texture_2d<f32>;
@group(0) @binding(3) var hero_b: texture_2d<f32>;
@group(0) @binding(4) var atlas: texture_2d<f32>;
@group(0) @binding(5) var thumbs: texture_2d_array<f32>;
@group(0) @binding(6) var amb_tex: texture_2d<f32>;
@group(0) @binding(7) var blur_tex: texture_2d<f32>;
@group(0) @binding(8) var data: texture_2d<f32>;
@group(0) @binding(9) var hist: texture_2d<f32>;
@group(0) @binding(10) var pictures: texture_2d<f32>;

struct I {
    @location(0) rect: vec4f, @location(1) clip: vec4f, @location(2) uv: vec4f, @location(3) c0: vec4f, @location(4) c1: vec4f,
    // edge top alpha, edge bottom alpha, edge width, radius
    @location(5) edge: vec4f,
    // kind, softness, layer, p1
    @location(6) k: vec4f,
    // x, y, clip feather, additive
    @location(7) ex: vec4f,
};
struct V {
    @builtin(position) pos: vec4f,
    // position inside the rect, logical px
    @location(0) p: vec2f,
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) rect: vec4f, @location(3) @interpolate(flat) clip: vec4f, @location(4) @interpolate(flat) uvr: vec4f,
    @location(5) @interpolate(flat) c0: vec4f, @location(6) @interpolate(flat) c1: vec4f, @location(7) @interpolate(flat) edge: vec4f,
    @location(8) @interpolate(flat) k: vec4f, @location(9) @interpolate(flat) ex: vec4f,
};
@vertex fn vs(@builtin(vertex_index) vi: u32, i: I) -> V {
    let c = vec2f(f32(vi & 1u), f32(vi >> 1u));
    var pad = 1.0;
    let kind = u32(i.k.x);
    if (kind == 1u) { pad = i.k.y * 2.2 + 2.0; }
    if (kind == 2u || kind == 3u || kind == 10u) { pad = 0.0; }
    let p = c * (i.rect.zw + 2.0 * pad) - pad;
    var w = 1.0;
    var at = i.rect.xy + p;
    if (kind == 5u) {
        // Tilt in 3D around the centre.
        let h = i.rect.zw * 0.5;
        let d = p - h;
        let depth = i.rect.z * 2.6;
        let cx = cos(i.ex.x); let sx = sin(i.ex.x); let cy = cos(i.ex.y); let sy = sin(i.ex.y);
        let z = -d.x * sy + d.y * sx * cy;
        let r = vec2f(d.x * cy + d.y * sx * sy, d.y * cx);
        w = 1.0 + z / depth;
        at = i.rect.xy + h + r / w;
    }
    if (kind == 2u && i.ex.x != 0.0) { let h = i.rect.zw * 0.5; let d = p - h; at = i.rect.xy + h + vec2f(d.x * cos(i.ex.x) - d.y * sin(i.ex.x), d.x * sin(i.ex.x) + d.y * cos(i.ex.x)); }
    let n = at / F.size * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0);
    return V(vec4f(n * w, 0.0, w), p, mix(i.uv.xy, i.uv.zw, p / max(i.rect.zw, vec2f(1e-4))), i.rect, i.clip, i.uv, i.c0, i.c1, i.edge, i.k, i.ex);
}

fn rbox(p: vec2f, half: vec2f, r0: f32) -> f32 {
    let r = min(r0, min(half.x, half.y));
    let q = abs(p) - half + r;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}
fn cover(d: f32) -> f32 { return clamp(0.5 - d * F.scale, 0.0, 1.0); }
fn over(dst: vec4f, src: vec4f) -> vec4f { return src + dst * (1.0 - src.a); }

@fragment fn fs(v: V) -> @location(0) vec4f {
    let kind = u32(v.k.x);
    let frag = v.pos.xy / F.scale;
    // Clip with an optional feathered top and bottom.
    var clip = 1.0;
    if (frag.x < v.clip.x || frag.x > v.clip.z || frag.y < v.clip.y || frag.y > v.clip.w) { discard; }
    if (v.ex.z > 0.0) { clip = smoothstep(0.0, v.ex.z, frag.y - v.clip.y) * smoothstep(0.0, v.ex.z, v.clip.w - frag.y); }
    let half = v.rect.zw * 0.5;
    let q = v.p - half;
    var out = vec4f(0.0);
    let ty = clamp(v.p.y / v.rect.w, 0.0, 1.0);

    if (kind == 2u || kind == 10u) {
        let a = textureSampleLevel(atlas, smp, v.uv, 0.0).r;
        var c = v.c0;
        if (kind == 10u) { c = mix(v.c0, v.c1, smoothstep(v.ex.x - v.ex.y, v.ex.x + v.ex.y, frag.x)); }
        out = vec4f(c.rgb, 1.0) * c.a * a;
    } else if (kind == 3u) {
        out = textureSampleLevel(pictures, smp, v.uv, 0.0) * v.c0.a;
    } else if (kind == 1u) {
        let s = v.k.y;
        let d = rbox(q, half, v.edge.w + s * 0.5);
        let a = 1.0 - smoothstep(-s, s, d);
        out = vec4f(v.c0.rgb, 1.0) * v.c0.a * a * a;
    } else if (kind == 8u) {
        // Capsule from uv.xy to uv.zw, relative to the rect.
        let pa = v.p - v.uvr.xy; let ba = v.uvr.zw - v.uvr.xy;
        let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
        let d = length(pa - ba * h);
        let core = clamp((v.k.y * 0.5 - d) * F.scale + 0.5, 0.0, 1.0);
        let halo = v.k.w * exp(-d * d / max(v.k.y * v.k.y * 6.0, 0.01));
        let c = mix(v.c0, v.c1, h);
        out = vec4f(c.rgb, 1.0) * c.a * min(core + halo, 1.0);
    } else if (kind == 9u) {
        // Arc: start turn, sweep turns, thickness.
        let r = half.x - v.uvr.z * 0.5;
        let ang = fract(atan2(q.x, -q.y) / 6.2831853 - v.uvr.x + 1.0);
        let d = abs(length(q) - r) - v.uvr.z * 0.5;
        let e0 = vec2f(sin(v.uvr.x * 6.2831853), -cos(v.uvr.x * 6.2831853)) * r;
        let a1 = (v.uvr.x + v.uvr.y) * 6.2831853;
        let e1 = vec2f(sin(a1), -cos(a1)) * r;
        var dd = d;
        if (ang > v.uvr.y) { dd = min(length(q - e0), length(q - e1)) - v.uvr.z * 0.5; }
        out = vec4f(v.c0.rgb, 1.0) * v.c0.a * cover(dd);
    } else {
        let d = rbox(q, half, v.edge.w);
        let a = cover(d);
        if (a <= 0.0) { discard; }
        var c = mix(v.c0, v.c1, ty);
        if (kind == 0u) { out = vec4f(c.rgb, 1.0) * c.a; }
        if (kind == 4u) {
            let t = textureSampleBias(thumbs, smp, v.uv, i32(v.k.z), -0.4);
            out = vec4f(t.rgb * v.c0.rgb, 1.0) * v.c0.a;
        }
        if (kind == 5u) {
            // Cross-dissolve through a noise front, with a moving sheen from the tilt.
            let n = noise(v.uv * 7.0) * 0.7 + noise(v.uv * 23.0) * 0.3;
            let m = smoothstep(n - 0.18, n + 0.18, v.k.w * 1.36 - 0.18);
            let push = (1.0 - abs(2.0 * m - 1.0)) * 0.03;
            let ta = textureSampleBias(hero_a, smp, v.uv + push * (n - 0.5), -0.5).rgb;
            let tb = textureSampleBias(hero_b, smp, v.uv - push * (n - 0.5), -0.5).rgb;
            var t = mix(ta, tb, m);
            let sh = dot(v.uv - 0.5, normalize(vec2f(1.0, 0.7))) - v.ex.y * 2.2 + v.ex.x * 1.6;
            t += vec3f(0.16) * exp(-sh * sh * 16.0) * (0.35 + min(length(v.ex.xy) * 5.0, 1.0));
            out = vec4f(t, 1.0) * v.c0.a;
        }
        if (kind == 6u) {
            // Glass: refract slightly at the rim, then tint.
            let rim = exp(min(d, 0.0) * 0.16);
            let dir = q / max(half, vec2f(1.0));
            let b = textureSampleLevel(blur_tex, smp, (frag - dir * rim * 9.0) / F.size, 0.0).rgb;
            var g = mix(b * 1.12, v.c0.rgb, v.c0.a);
            g += rim * 0.035 * b;
            out = vec4f(g, 1.0) * v.k.w;
        }
        if (v.edge.z > 0.0) {
            // One lit line that fades from the top edge to the bottom one.
            let e = cover(abs(d + v.edge.z * 0.5) - v.edge.z * 0.5) * mix(v.edge.x, v.edge.y, pow(ty, 0.6));
            var ec = vec3f(1.0);
            if (kind == 0u || kind == 6u) { ec = v.uvr.xyz; }
            var fa = 1.0;
            if (kind == 6u) { fa = v.k.w; }
            if (kind == 4u || kind == 5u) { fa = v.c0.a; }
            out = over(out, vec4f(ec, 1.0) * e * fa);
        }
        out *= a;
    }
    out *= clip;
    out.a *= 1.0 - v.ex.w;
    return out;
}

// ---- backdrop composite, with grain that also hides banding
struct W { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn vs_full(@builtin(vertex_index) i: u32) -> W {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return W(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}
@fragment fn fs_room(v: W) -> @location(0) vec4f {
    let c = textureSampleLevel(amb_tex, smp, v.uv, 0.0).rgb;
    // A hair of dither hides banding; film grain on top only when asked for.
    let px = floor(v.pos.xy);
    let g = hash21(px) + hash21(px + 71.7) - 1.0;
    return vec4f(c + g * (0.004 + F.amb.y * (0.4 + dot(c, vec3f(0.6)))), 1.0);
}

// ---- visualizers: full-rect fragment programs over the analysis textures
fn spec(x: f32) -> f32 {
    let f = clamp(x, 0.0, 1.0) * 255.0;
    let i = i32(f);
    return mix(textureLoad(data, vec2i(i, 0), 0).r, textureLoad(data, vec2i(min(i + 1, 255), 0), 0).r, fract(f));
}
fn peak(x: f32) -> f32 { return textureLoad(data, vec2i(i32(clamp(x, 0.0, 1.0) * 255.0), 1), 0).r; }
// Pictures that would run past their frame melt into the background instead of being cut.
fn rim_fade(p: vec2f, sz: vec2f) -> f32 { let d = min(min(p.x, sz.x - p.x), min(p.y, sz.y - p.y)); return smoothstep(0.0, min(sz.x, sz.y) * 0.16, d); }
fn past(x: f32, age: f32) -> f32 {
    // Rows are written in a ring; row centres sit at half-integers.
    let y = fract(F.misc.z - age);
    return textureSampleLevel(hist, smp, vec2f(clamp(x, 0.002, 0.998), y), 0.0).r;
}
fn ramp(t: f32) -> vec3f {
    let x = clamp(t, 0.0, 1.0) * 3.0;
    if (x < 1.0) { return mix(F.pal[3].rgb, F.pal[1].rgb, x); }
    if (x < 2.0) { return mix(F.pal[1].rgb, F.pal[0].rgb, x - 1.0); }
    return mix(F.pal[0].rgb, vec3f(1.0), (x - 2.0) * 0.75);
}
fn vivid(c: vec3f) -> vec3f { let m = max(c.r, max(c.g, c.b)); return c / max(m, 0.25) * 0.98; }

@fragment fn fs_vis(v: V) -> @location(0) vec4f {
    let mode = u32(v.k.x);
    let uv = v.p / v.rect.zw;
    let sz = v.rect.zw;
    let a = v.c0.a;
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) { discard; }
    var c = vec3f(0.0);
    var al = 0.0;
    let px = 1.0 / F.scale;
    if (mode == 0u) {
        // Bars with falling caps and a soft reflection.
        let n = floor(clamp(sz.x / 13.0, 24.0, 128.0));
        let cell = uv.x * n;
        let i = floor(cell);
        let fx = (fract(cell) - 0.5) * sz.x / n;
        let hw = sz.x / n * 0.33;
        var h = 0.0; var pk = 0.0;
        for (var j = 0; j < 3; j++) { let s = (i + (f32(j) + 0.5) / 3.0) / n; h = max(h, spec(s)); pk = max(pk, peak(s)); }
        let base = 0.80;
        let y = base - uv.y;
        let top = h * base * 0.94;
        let body = clamp((hw - abs(fx)) * F.scale + 0.5, 0.0, 1.0);
        let g = clamp(y / max(base, 0.01), 0.0, 1.0);
        let tone = mix(vivid(F.pal[1].rgb), vivid(F.pal[0].rgb), g * 1.3);
        if (y >= 0.0) {
            let r = hw;
            let dy = (y - top) * sz.y + r;
            let d = select(abs(fx), length(vec2f(fx, dy)), dy > 0.0) - hw;
            let on = clamp(-d * F.scale + 0.5, 0.0, 1.0);
            c = mix(tone * 0.55, mix(tone, vec3f(1.0), 0.35), clamp(y / max(top, 0.02), 0.0, 1.0));
            al = on * (0.35 + 0.65 * clamp(y / max(top, 0.02), 0.0, 1.0));
            let cap = clamp((1.2 - abs((y - pk * base * 0.94) * sz.y - 5.0)) * F.scale + 0.5, 0.0, 1.0) * body * step(0.012, pk);
            c = mix(c, F.ink.rgb, cap); al = max(al, cap * 0.85);
        } else {
            let ry = -y * 1.0;
            let on = body * step(ry * 2.4, top) ;
            al = on * 0.22 * pow(max(1.0 - ry / (1.0 - base), 0.0), 2.0);
            c = tone;
        }
    } else if (mode == 1u) {
        // Aurora: layered curtains hanging off the spectrum curve and its recent past.
        for (var l = 0; l < 5; l++) {
            let f = f32(l);
            let age = f * 0.045;
            let sway = 0.018 * sin(F.time * (0.5 + 0.13 * f) + uv.x * (5.0 + f) + f);
            var s = 0.0;
            if (l == 0) { s = spec(uv.x); } else { s = past(uv.x + sway, age); }
            let mid = 0.70 - s * 0.58 - f * 0.012;
            let d = uv.y - mid;
            let fall = exp(-max(d, 0.0) * (5.0 + f * 1.6)) * step(0.0, d);
            let line = exp(-abs(d) * sz.y * (0.55 - 0.07 * f));
            let rays = 0.65 + 0.35 * noise(vec2f(uv.x * 46.0 + f * 9.0 + sway * 40.0, F.time * 0.35 + f));
            let tone = vivid(mix(F.pal[l % 4].rgb, F.pal[(l + 1) % 4].rgb, uv.x));
            let k = (1.0 - f * 0.17);
            c += tone * fall * rays * 0.42 * k * (0.25 + s * 1.3) + mix(tone, vec3f(1.0), 0.6) * line * k * 0.8;
        }
        al = clamp(max(c.r, max(c.g, c.b)), 0.0, 1.0);
        c /= max(al, 1e-3);
    } else if (mode == 2u) {
        // Ridges: the last few seconds as a landscape, near rows hiding far ones.
        let rows = 34;
        for (var r = 0; r < rows; r++) {
            let f = f32(r) / f32(rows - 1);
            let persp = mix(1.0, 0.46, f);
            let x = (uv.x - 0.5) / persp + 0.5;
            let base = mix(0.93, 0.27, pow(f, 0.8));
            if (x < 0.0 || x > 1.0) { continue; }
            // The scan is quantised so ridges slide back smoothly instead of shimmering.
            let edge = smoothstep(0.0, 0.10, x) * smoothstep(1.0, 0.90, x);
            let h = pow(past(x, f * 0.62 + 0.004), 1.5) * edge * 0.30 * persp;
            let y = base - h;
            if (uv.y > y - 1.5 * px / sz.y) {
                let line = clamp(1.0 - abs(uv.y - y) * sz.y * 0.85, 0.0, 1.0);
                let tone = mix(vivid(F.pal[0].rgb), vivid(F.pal[1].rgb), f);
                let fade = pow(1.0 - f, 0.7) * 0.92 + 0.08;
                c = mix(tone, vec3f(1.0), 0.35 + 0.5 * clamp(h * 6.0, 0.0, 1.0)) * line * fade + tone * 0.06 * fade * exp(-(uv.y - y) * 26.0);
                al = max(line * fade, 0.86 * smoothstep(0.0, 0.02, base + 0.03 - uv.y) + 0.0);
                c = c / max(al, 1e-3);
                break;
            }
        }
    } else if (mode == 3u) {
        // Waterfall spectrogram: time runs right to left, pitch upwards.
        let age = (1.0 - uv.x) * 0.985;
        let s = past(1.0 - uv.y, age);
        // Dark until something sounds, then the artwork's colour, white only at the peaks.
        let e = clamp((s - 0.22) / 0.74, 0.0, 1.0);
        let lo = vivid(F.pal[1].rgb); let hi = vivid(F.pal[0].rgb);
        c = mix(lo * 0.42, hi, smoothstep(0.30, 0.78, e));
        c = mix(c, vec3f(1.0, 0.97, 0.93), smoothstep(0.66, 1.0, e) * 0.92);
        al = pow(e, 1.35) * 0.96 * smoothstep(0.0, 0.12, uv.x);
        let now = exp(-(1.0 - uv.x) * sz.x * 0.09);
        c = mix(c, vec3f(1.0), now * e); al = max(al, now * 0.35 * e);
    } else if (mode == 4u) {
        // Halo: the spectrum wrapped round a disc, mirrored so it closes seamlessly.
        let m = min(sz.x, sz.y);
        let p = (v.p - sz * 0.5) / m;
        let r = length(p);
        let ang = abs(atan2(p.x, p.y)) / 3.14159265;
        let r0 = 0.215 + 0.012 * F.audio.w;
        let n = 96.0;
        let i = floor(ang * n);
        let s = spec((i + 0.5) / n * 0.96);
        let len = 0.012 + s * 0.225;
        let arcw = abs(fract(ang * n) - 0.5) / n * 3.14159265 * r * m;
        let wd = 3.14159265 * r0 * m / n * 0.30;
        let along = r - r0;
        let on = clamp((wd - arcw) * F.scale + 0.5, 0.0, 1.0) * step(0.0, along) * clamp((len - along) * m * F.scale + 0.5, 0.0, 1.0);
        let tone = mix(vivid(F.pal[0].rgb), vivid(F.pal[1].rgb), ang);
        let ring = exp(-abs(r - r0 + 0.008) * m * 0.55);
        let glow = exp(-max(along, 0.0) * 9.0) * step(0.0, along) * (0.10 + 0.5 * past(ang * 0.96, 0.02));
        c = mix(tone, vec3f(1.0), clamp(along / 0.24, 0.0, 0.7)) * on + F.ink.rgb * ring * 0.5 + tone * glow;
        al = clamp(on + ring * 0.5 + glow, 0.0, 1.0);
        c /= max(al, 1e-3);
    } else if (mode == 5u) {
        // Nebula: a slow fluid stirred by bass and lit by treble.
        let asp = sz.x / sz.y;
        var p = (uv - 0.5) * vec2f(asp, 1.0) * 2.0;
        let t = F.amb.z * 0.22;
        let rot = 0.25 * sin(t * 0.7) + F.audio.x * 0.22;
        p = mat2x2f(cos(rot), sin(rot), -sin(rot), cos(rot)) * p;
        let r = length(p);
        p *= 1.0 - 0.16 * F.audio.w * exp(-r * 1.3);
        let q = vec2f(fbm(p * 1.1 + vec2f(t, 0.0)), fbm(p * 1.1 + vec2f(4.7, 2.8 - t)));
        let w = vec2f(fbm(p * 1.4 + 3.2 * q + vec2f(1.7 - t * 0.6, 9.2)), fbm(p * 1.4 + 3.2 * q + vec2f(8.3, 2.8 + t * 0.7)));
        let f = fbm(p * 1.2 + 2.6 * w);
        let fil = pow(1.0 - abs(2.0 * f - 1.0), 5.0 - 2.4 * F.audio.y);
        let c0 = mix(vivid(F.pal[1].rgb), vivid(F.pal[0].rgb), smoothstep(0.25, 0.75, w.x));
        let c1 = mix(c0, vivid(F.pal[2].rgb), smoothstep(0.35, 0.8, q.y));
        let s = spec(clamp(length(w) * 0.75, 0.0, 1.0));
        c = c1 * (pow(f, 2.2) * 1.5 * (0.5 + F.audio.x * 0.9) + fil * (0.25 + 1.1 * s));
        c += vec3f(1.0) * pow(fil, 5.0) * (0.15 + F.audio.z * 1.5);
        c = 1.0 - exp(-c * 1.5);
        let ed = smoothstep(0.0, 0.16, uv.x) * smoothstep(1.0, 0.84, uv.x) * smoothstep(0.0, 0.2, uv.y) * smoothstep(1.0, 0.8, uv.y);
        al = clamp(max(c.r, max(c.g, c.b)) * 1.15, 0.0, 1.0) * ed;
        c /= max(al / max(ed, 1e-3), 1e-3);
    } else if (mode == 6u) {
        // Vinyl: every groove is a moment, the newest cut at the rim.
        let m = min(sz.x, sz.y); let p = (v.p - sz * 0.5) / m; let r = length(p) * 2.0;
        let ang = abs(atan2(p.x, p.y) ) / 3.14159265;
        let age = clamp((0.98 - r) / 0.66, 0.0, 1.0);
        let s = past(ang * 0.92 + 0.02, age * 0.9 + 0.004);
        let groove = 0.55 + 0.45 * cos(r * m * 0.5 * 1.05);
        let sheen = pow(abs(cos(atan2(p.y, p.x) - 0.7 + 0.15 * sin(F.time * 0.4))), 10.0);
        let on = smoothstep(0.985, 0.975, r) * smoothstep(0.31, 0.32, r);
        let e = smoothstep(0.18, 0.95, s);
        c = mix(vivid(F.pal[1].rgb), vivid(F.pal[0].rgb), e) * e * (1.25 - 0.55 * age) + vec3f(0.035 + 0.16 * sheen * groove);
        c = mix(c, vec3f(1.0), pow(e, 4.0) * 0.55) * (0.6 + 0.4 * groove);
        al = on * 0.96;
    } else if (mode == 7u) {
        // Tunnel: flying through the last few seconds.
        var p = (v.p - sz * 0.5) / min(sz.x, sz.y);
        p += 0.07 * vec2f(sin(F.amb.z * 0.5), cos(F.amb.z * 0.41));
        let r = max(length(p), 1e-3); let an = atan2(p.y, p.x) / 6.2831853 + 0.5;
        let z = 0.16 / r;
        let age = clamp(z * 0.30 - 0.05, 0.0, 0.95);
        let band = abs(fract(an + 0.04 * z + F.amb.z * 0.012) * 2.0 - 1.0);
        let s = past(band * 0.94 + 0.02, age);
        let cell = abs(fract(band * 24.0) - 0.5) * 2.0; let ring = abs(fract(z * 2.6 + F.amb.z * 0.8) - 0.5) * 2.0;
        let wall = smoothstep(0.05, 0.35, 1.0 - cell) * smoothstep(0.03, 0.25, 1.0 - ring);
        let fog = exp(-z * 0.62) * smoothstep(0.0, 0.10, r);
        c = mix(vivid(F.pal[1].rgb), vivid(F.pal[0].rgb), band) * (0.04 + pow(s, 1.8) * 2.2) * wall;
        c += vec3f(1.0) * pow(s, 6.0) * wall * 0.8;
        c = 1.0 - exp(-c * 1.5);
        al = clamp(max(c.r, max(c.g, c.b)) * 1.1, 0.0, 1.0) * fog * 1.25;
        let m1 = max(c.r, max(c.g, c.b)); c /= max(m1, 1e-3); al = min(al, 1.0) * rim_fade(v.p, sz);
    } else if (mode == 8u) {
        // Mercury: one body of liquid metal, pulled out by each band.
        let m = min(sz.x, sz.y); let p = (v.p - sz * 0.5) / m;
        var f = 0.0; var g = vec2f(0.0);
        for (var i = 0; i < 9; i++) {
            let n = f32(i); let s = spec((n + 0.7) / 9.6);
            let a0 = n * 0.698 + F.amb.z * (0.16 + 0.02 * n) ;
            let c1 = vec2f(cos(a0), sin(a0)) * (0.10 + 0.22 * s) * step(0.5, n);
            let rr = select(0.075 + 0.075 * s, 0.17 + 0.04 * F.audio.w, i == 0);
            let d = p - c1; let q2 = dot(d, d) + 0.0006; f += rr * rr / q2; g -= 2.0 * rr * rr * d / (q2 * q2);
        }
        let on = smoothstep(1.55, 1.55 + 26.0 / m, f);
        let nz = clamp(1.0 - 1.55 / f, 0.0, 1.0); let nrm = normalize(vec3f(normalize(g + vec2f(1e-5)) * (1.0 - nz), nz + 0.18));
        let env = 0.5 + 0.5 * sin(nrm.y * 5.0 + nrm.x * 3.0 + F.amb.z * 0.3 + noise(p * 6.0) * 0.8);
        let spc = pow(max(dot(nrm, normalize(vec3f(-0.45, -0.7, 0.62))), 0.0), 26.0);
        c = mix(vivid(F.pal[1].rgb) * 0.22, vivid(F.pal[0].rgb), env * env) + vec3f(1.0) * spc + 0.25 * pow(1.0 - nz, 3.0) * vivid(F.pal[2].rgb);
        let halo = exp(-max(1.55 - f, 0.0) * 3.4) * 0.30;
        c = mix(vivid(F.pal[0].rgb), c, on); al = max(on, halo * (0.5 + F.audio.x));
    } else if (mode == 9u) {
        // Ribbons: ten strands, each tied to its own part of the spectrum.
        for (var i = 0; i < 10; i++) {
            let n = f32(i); let s = spec((n + 0.6) / 10.5);
            let ph = F.amb.z * (0.45 + 0.05 * n) + n * 0.8;
            let env = sin(uv.x * 3.14159265);
            let y = 0.5 + env * (sin(uv.x * (3.2 + n * 0.42) + ph) * (0.05 + 0.34 * s) + 0.05 * sin(uv.x * 9.0 - ph * 1.7));
            let wd = (0.9 + 7.0 * s * abs(sin(uv.x * 4.0 + ph * 0.8))) / sz.y;
            let d = abs(uv.y - y);
            let k = smoothstep(wd + 1.2 / sz.y, wd, d) * (0.45 + 0.55 * s) + exp(-d * sz.y * 0.06) * 0.10 * s;
            c += mix(vivid(F.pal[i % 4].rgb), vec3f(1.0), 0.15 + 0.3 * s) * k * (0.35 + 0.65 * env);
        }
        c = 1.0 - exp(-c * 1.25);
        al = clamp(max(c.r, max(c.g, c.b)), 0.0, 1.0); c /= max(al, 1e-3);
    } else if (mode == 10u) {
        // Skyline: glass towers with their own reflection.
        let n = floor(clamp(sz.x / 34.0, 14.0, 44.0)); let hz = 0.72;
        for (var l = 2; l >= 0; l--) {
            let f = f32(l); let sc = n * (1.0 + 0.35 * f); let cell = uv.x * sc + f * 0.37; let i = floor(cell);
            let s = select(past((i + 0.5) / sc, 0.05 * f), spec((i + 0.5) / sc), l == 0);
            let hgt = (0.03 + 0.60 * s) * (1.0 - 0.05 * f); let fx = fract(cell); let gap = 0.08 + 0.04 * f;
            let y = select(hz - uv.y, (uv.y - hz) * 1.7, uv.y > hz);
            let on = step(gap, fx) * step(fx, 1.0 - gap) * smoothstep(0.0, 2.0 / sz.y, hgt - y);
            let win = step(0.35, fract(fx * 4.0)) * step(0.42, fract(y * sz.y / 13.0)) * step(0.62 - 0.5 * s, hash21(vec2f(i + f * 40.0, floor(y * sz.y / 13.0))));
            let tone = vivid(mix(F.pal[1].rgb, F.pal[0].rgb, y / 0.62));
            let face = tone * (0.10 + 0.20 * y / 0.6) * (1.0 - 0.22 * f) + tone * win * (0.35 + 0.65 * s) * (1.0 - 0.3 * f) + vec3f(1.0) * smoothstep(5.0 / sz.y, 0.0, hgt - y) * 0.55 * (1.0 - 0.3 * f);
            let dim = select(1.0, 0.30 * smoothstep(1.0, hz, uv.y), uv.y > hz);
            c = mix(c, face, on); al = mix(al, dim, on);
        }
    } else if (mode == 11u) {
        // Ripple: rings leave the centre with every sound and carry its colour outwards.
        let m = min(sz.x, sz.y); let p = (v.p - sz * 0.5) / m; let r = length(p);
        let an = atan2(p.y, p.x);
        for (var i = 0; i < 26; i++) {
            let f = f32(i) / 26.0; let s = past(0.10 + 0.55 * f, f * 0.55 + 0.004);
            let rr = 0.05 + f * 0.62 + 0.018 * s * sin(an * (3.0 + floor(f * 5.0)) + f * 9.0 + F.amb.z * 0.5);
            let d = abs(r - rr) * m;
            let k = smoothstep(1.0 + 2.6 * s, 0.0, d) * (0.10 + 0.95 * s) + exp(-d * 0.16) * 0.10 * s;
            c += mix(vivid(F.pal[0].rgb), vivid(F.pal[1].rgb), f) * k * (1.0 - f * 0.75);
        }
        c = 1.0 - exp(-c * 1.5);
        al = clamp(max(c.r, max(c.g, c.b)), 0.0, 1.0); c /= max(al, 1e-3);
        al *= rim_fade(v.p, sz);
    } else {
        // Cover: the sleeve itself, sliced into strips the spectrum pulls apart.
        let m = min(sz.x, sz.y) * 0.86; let p = (v.p - sz * 0.5) / m + 0.5;
        let n = 64.0; let row = floor(p.y * n); let s = spec(1.0 - (row + 0.5) / n);
        let sway = (s * s) * 0.30 * sin(row * 0.55 + F.amb.z * 1.6);
        let x = p.x - sway; let inside = step(0.0, x) * step(x, 1.0) * step(0.0, p.y) * step(p.y, 1.0);
        let split = 0.012 * s;
        let ta = vec3f(textureSampleLevel(hero_a, smp, vec2f(x - split, p.y), 0.0).r, textureSampleLevel(hero_a, smp, vec2f(x, p.y), 0.0).g, textureSampleLevel(hero_a, smp, vec2f(x + split, p.y), 0.0).b);
        let tb = vec3f(textureSampleLevel(hero_b, smp, vec2f(x - split, p.y), 0.0).r, textureSampleLevel(hero_b, smp, vec2f(x, p.y), 0.0).g, textureSampleLevel(hero_b, smp, vec2f(x + split, p.y), 0.0).b);
        c = mix(ta, tb, F.misc.w) * (0.78 + 0.5 * s); al = inside;
    }
    al *= a;
    return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)) * al, al);
}
