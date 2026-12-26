// The room: slow light in the artwork's colours, drawn at quarter resolution.
@group(0) @binding(2) var hero_a: texture_2d<f32>;
@group(0) @binding(3) var hero_b: texture_2d<f32>;

struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}
fn light(uv: vec2f, c: vec2f, r: f32) -> f32 {
    let d = length(uv - c) / r;
    return exp(-d * d * 2.2);
}
fn sleeve(uv: vec2f, lod: f32) -> vec3f {
    // Mirror past the edges so a warped sleeve never shows a border.
    let m = 1.0 - abs(fract(uv * 0.5) * 2.0 - 1.0);
    return mix(textureSampleLevel(hero_a, smp, m, lod).rgb, textureSampleLevel(hero_b, smp, m, lod).rgb, F.misc.w);
}
fn blend4(x: f32) -> vec3f {
    let f = clamp(x, 0.0, 1.0) * 3.0;
    var c = mix(F.pal[0].rgb, F.pal[1].rgb, smoothstep(0.0, 1.0, f));
    c = mix(c, F.pal[2].rgb, smoothstep(1.0, 2.0, f));
    return mix(c, F.pal[3].rgb, smoothstep(2.0, 3.0, f));
}
fn turn(p: vec2f, a: f32) -> vec2f { let s = sin(a); let c = cos(a); return vec2f(p.x * c - p.y * s, p.x * s + p.y * c); }

@fragment fn fs(v: V) -> @location(0) vec4f {
    // Animated background off: the theme's own colour, exactly.
    if (F.opt.y > 0.5) { return vec4f(F.bg.rgb, 1.0); }
    let asp = F.size.x / F.size.y;
    let p = vec2f(v.uv.x * asp, v.uv.y);
    let c0 = vec2f((v.uv.x - 0.5) * asp, v.uv.y - 0.5);
    let t = F.amb.z;
    let np = F.misc.x;
    let hit = F.audio.w; let en = F.audio.x;
    let mode = i32(F.opt.x + 0.5);
    // Domain warp: folds of light rather than round blobs.
    let q = vec2f(fbm(p * 1.3 + vec2f(t * 0.05, -t * 0.03)), fbm(p * 1.3 + vec2f(5.2 - t * 0.04, 1.3 + t * 0.035)));
    let w = p + (q - 0.5) * 1.15;
    let drift = vec2f(sin(t * 0.11), cos(t * 0.087));
    let k = hit * 0.10 + en * 0.12;
    var col = vec3f(0.0);
    if (mode == 0) {
        // Smoke
        let l0 = light(w, vec2f(asp * 0.16, 0.12) + drift * 0.08, 0.72 + k);
        let l1 = light(w, vec2f(asp * 0.88, 0.30) - drift * 0.10, 0.62 + k * 0.8);
        let l2 = light(w, vec2f(asp * 0.62, 1.02) + drift.yx * 0.12, 0.70 + k);
        let l3 = light(w, vec2f(asp * 0.05, 0.92) - drift.yx * 0.08, 0.55);
        let folds = 0.55 + 0.45 * smoothstep(0.2, 0.8, fbm(w * vec2f(2.2, 5.0) + q * 2.0));
        col = (F.pal[0].rgb * l0 + F.pal[1].rgb * l1 + F.pal[2].rgb * l2 * 0.85 + F.pal[3].rgb * l3 * 0.8) * folds;
        // On the full-screen player the sleeve itself melts into the room.
        let art = sleeve((v.uv - 0.5) * vec2f(0.72, 0.72 / asp) + 0.5 + (q - 0.5) * 0.34, 5.5);
        col = mix(col, col * 0.55 + art * art * 0.75 * folds, np);
    } else if (mode == 1) {
        // Liquid sleeve: the cover poured across the window and stirred by the music.
        let r = vec2f(fbm(c0 * 1.5 + q * 2.2 + vec2f(t * 0.07, 0.0)), fbm(c0 * 1.5 + q * 2.2 + vec2f(3.1, 7.7 - t * 0.06)));
        let uv = c0 * (0.62 - 0.05 * hit) + 0.5 + (r - 0.5) * (0.85 + 0.35 * en) + drift * 0.05;
        let a = sleeve(uv, 3.2);
        let shade = 0.55 + 0.75 * smoothstep(0.25, 0.8, r.x);
        col = a * a * shade * 1.5 + a * 0.10;
    } else if (mode == 2) {
        // Kaleidoscope: six mirrored wedges of the cover, turning slowly.
        let r = length(c0);
        let seg = 6.2831853 / 6.0;
        var an = atan2(c0.y, c0.x) + t * 0.035;
        an = abs(fract(an / seg) - 0.5) * seg;
        let z = r * (0.72 - 0.08 * hit) + 0.05 * sin(t * 0.13);
        let uv = turn(vec2f(cos(an), sin(an)) * z, t * 0.05) + 0.5 + drift * 0.18;
        let a = sleeve(uv, 3.4);
        // Mostly black covers still throw light: the palette fills the facets the sleeve leaves dark.
        let facet = 0.5 + 0.5 * sin(r * 5.0 - t * 0.12 + abs(an) * 7.0);
        let glow = mix(F.pal[0].rgb, F.pal[1].rgb, facet); let own = a * a * (1.15 + 0.5 * en);
        col = max(own, glow * glow * (0.10 + 0.42 * facet * facet) * (1.0 + 0.6 * en)) * (0.45 + 0.75 * exp(-r * r * 1.4));
    } else if (mode == 3) {
        // Silk: one long cloth lit from above.
        let u = p.x * 0.9 + 0.35 * sin(p.y * 1.7 + t * 0.09) + q.x * 1.1;
        var hgt = 0.0;
        for (var i = 0; i < 4; i++) { let f = f32(i); hgt += sin(u * (2.2 + f * 1.9) + p.y * (1.5 - f * 0.8) + t * (0.12 + 0.05 * f) + f * 2.1) / (1.6 + f); }
        let fold = 0.5 + 0.5 * sin(hgt * 2.4 + en * 1.2);
        let edge = pow(1.0 - abs(fold * 2.0 - 1.0), 3.0);
        col = blend4(fract(0.12 + 0.22 * hgt + v.uv.y * 0.28)) * (0.10 + 0.72 * fold * fold + 0.35 * edge * (0.5 + hit));
    } else if (mode == 4) {
        // Aurora: curtains over a dark horizon.
        for (var i = 0; i < 4; i++) {
            let f = f32(i);
            let base = 0.30 + 0.12 * f + 0.10 * sin(p.x * (1.3 + 0.4 * f) + t * (0.10 + 0.03 * f) + f * 1.7) + 0.10 * (fbm(vec2f(p.x * 1.6 + f * 5.0, t * 0.06)) - 0.5);
            let d = base - v.uv.y;
            let ray = 0.45 + 0.75 * noise(vec2f(p.x * (9.0 + 3.0 * f) + sin(t * 0.2 + f) * 1.2, t * 0.22 + f * 9.0));
            let up = exp(-max(d, 0.0) * (3.4 - 1.1 * en)) * smoothstep(-0.05, 0.02, d);
            col += F.pal[i].rgb * up * ray * (0.52 + 0.45 * hit);
        }
        col += F.pal[1].rgb * 0.10 * smoothstep(0.55, 1.1, v.uv.y);
    } else if (mode == 5) {
        // Tide: slow rings meeting on dark water.
        var s = 0.0;
        for (var i = 0; i < 4; i++) { let f = f32(i); let c = vec2f(asp * (0.5 + 0.42 * sin(f * 2.4 + t * 0.03)), 0.5 + 0.44 * cos(f * 1.9 - t * 0.026)); s += sin(length(p + (q - 0.5) * 0.35 - c) * (13.0 + 2.0 * f) - t * (0.55 + 0.1 * f)); }
        let c = pow(0.5 + 0.125 * s, 3.0 - 1.2 * en);
        col = blend4(v.uv.y * 0.6 + q.x * 0.45) * (c * (1.5 + 1.2 * hit) + 0.08);
    } else if (mode == 6) {
        // Lava: heavy drops that merge and part.
        var f0 = 0.0; var tone = vec3f(0.0);
        for (var i = 0; i < 7; i++) {
            let f = f32(i);
            let c = vec2f(asp * (0.5 + 0.40 * sin(f * 1.7 + t * (0.035 + 0.006 * f))), 0.5 + 0.52 * sin(f * 2.3 + t * (0.05 + 0.009 * f)));
            let r = 0.13 + 0.05 * sin(f * 3.1) + 0.045 * hit + 0.03 * en;
            let d = p + (q - 0.5) * 0.16 - c;
            let g = r * r / (dot(d, d) + 0.004);
            f0 += g; tone += F.pal[i % 4].rgb * g;
        }
        tone /= max(f0, 0.001);
        let body = smoothstep(0.75, 1.5, f0);
        col = tone * (body * 0.62 + 0.55 * smoothstep(0.6, 0.95, f0) * (1.0 - smoothstep(0.95, 1.7, f0)) + 0.10 * f0);
    } else if (mode == 7) {
        // Dusk: a horizon that breathes.
        let hz = 0.70 + 0.02 * sin(t * 0.05);
        let d = v.uv.y - hz;
        let sun = exp(-dot(c0 - vec2f(0.0, hz - 0.5), c0 - vec2f(0.0, hz - 0.5)) * (6.5 - 2.6 * hit - 1.5 * en));
        let bands = 0.82 + 0.18 * sin(d * 46.0 + q.x * 5.0 - t * 0.2) * smoothstep(0.0, 0.05, d);
        col = blend4(clamp(1.0 - v.uv.y / hz, 0.0, 1.0)) * exp(-max(-d, 0.0) * 1.9) * 0.55 + F.pal[0].rgb * sun * 1.15;
        col *= mix(1.0, 0.55 * bands, smoothstep(-0.004, 0.012, d));
    } else if (mode == 8) {
        // Prism: light through cut glass.
        var g = 0.0; var hue = 0.0;
        for (var i = 0; i < 5; i++) { let f = f32(i); let r = turn(c0 + (q - 0.5) * 0.10, f * 1.13 + t * 0.022 * (1.0 + f * 0.3)); let e = abs(fract(r.x * (0.9 + f * 0.27) + t * 0.018 * (f - 2.0)) - 0.5) * 2.0; g += pow(e, 5.0) * (0.55 + 0.16 * f); hue += e * 0.22; }
        col = blend4(fract(hue + t * 0.01)) * (0.12 + 0.55 * g * (0.65 + 0.8 * en) + 0.3 * hit * g);
    } else {
        // Still: two colours, no movement.
        col = mix(F.pal[0].rgb, F.pal[1].rgb, smoothstep(0.1, 0.95, v.uv.x * 0.6 + v.uv.y * 0.5)) * (0.42 - 0.16 * v.uv.y);
    }
    let s = F.amb.x * (1.0 + 0.18 * hit);
    let vig = 1.0 - 0.55 * smoothstep(0.35, 1.25, length((v.uv - 0.5) * vec2f(1.25, 1.05)));
    if (F.misc.y > 0.5 && np < 0.5) {
        // Light skins: tint paper instead of lighting a dark room.
        let m = max(col.r, max(col.g, col.b));
        let hue = col / max(m, 0.02);
        let amt = clamp(s * m * 0.85, 0.0, 0.46);
        return vec4f(F.bg.rgb * mix(vec3f(1.0), 0.45 + 0.55 * hue, amt), 1.0);
    }
    let lit = 1.0 - exp(-col * s * 1.25);
    return vec4f(F.bg.rgb + lit * vig, 1.0);
}
