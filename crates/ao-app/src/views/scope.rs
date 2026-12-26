//! Visualizers. Shader modes draw in one quad; oscilloscope, vectorscope and meters are real traces of the samples.
use super::*;

pub const MODES: [&str; 16] = ["Spectrum", "Aurora", "Ridges", "Waterfall", "Halo", "Nebula", "Oscilloscope", "Vectorscope", "Meters", "Vinyl", "Tunnel", "Mercury", "Ribbons", "Skyline", "Ripple", "Cover strips"];

pub fn page(ui: &mut Ui, st: &mut State, r: Rect) {
    let foot = ui.foot;
    let v = rect(r.x - 10.0, r.y + 40.0, r.w + 20.0, ui.h - r.y - foot - 114.0);
    draw(ui, st, st.set.vis.min(MODES.len() - 1), v, 1.0);
    chips(ui, st, r.cx(), ui.h - foot - 52.0, r.w);
    let q = ui.touch(id("scope-pg", 0), v);
    if q.double { st.open = true; st.set.stage = 2; }
}

/// As many rows as the width asks for, built upwards so the last one stays put.
pub fn chips(ui: &mut Ui, st: &mut State, cx: f32, y: f32, max: f32) {
    let ws: Vec<f32> = MODES.iter().map(|m| ui.t.width(m, style(Face::Medium, 12.0)) + 24.0).collect();
    let wide = |a: usize, b: usize| ws[a..b].iter().sum::<f32>() + (b - a).saturating_sub(1) as f32 * 6.0;
    let n = MODES.len();
    let rows = (1..=n).find(|k| { let c = n.div_ceil(*k); (0..n).step_by(c).all(|i| wide(i, (i + c).min(n)) <= max) }).unwrap_or(n);
    let per = n.div_ceil(rows);
    for (i, m) in MODES.iter().enumerate() {
        let (row, a) = (i / per, i / per * per);
        let x = cx - wide(a, (a + per).min(n)) / 2.0 + wide(a, i) + if i > a { 6.0 } else { 0.0 };
        let y = y + if rows == 1 { 0.0 } else { 17.0 } - (rows - 1 - row) as f32 * 34.0;
        if ui.chip(id("mode", i as u64), x, y, m, st.set.vis == i).0 { st.set.vis = i; st.save_soon(); }
    }
}

pub fn draw(ui: &mut Ui, st: &mut State, mode: usize, r: Rect, alpha: f32) {
    let e = ui.anim_from(id("vis-in", mode as u64), 0.0, 1.0, GLIDE).clamp(0.0, 1.0);
    let old = ui.fade;
    ui.fade *= alpha * e;
    match mode {
        0..=5 => {
            let r = if mode == 5 { rect(0.0, 0.0, ui.w, ui.h) } else if mode == 4 { let m = r.w.min(r.h); rect(r.cx() - r.w / 2.0, r.cy() - m / 2.0, r.w, m) } else { r };
            ui.vis(mode as u32, r, 1.0);
            if mode == 4 && st.now.is_some() {
                let d = r.w.min(r.h) * (0.40 + 0.02 * st.listen.kick);
                let m = st.hero_slot as f32;
                ui.hero(rect(r.cx() - d / 2.0, r.cy() - d / 2.0, d, d), d / 2.0, (0.0, 0.0), m, 1.0);
            }
        }
        6 => oscilloscope(ui, st, r),
        7 => vectorscope(ui, st, r),
        8 => meters(ui, st, r),
        _ => ui.vis(mode as u32 - 3, r, 1.0),
    }
    ui.fade = old;
}

fn grid_line(ui: &mut Ui, p: (f32, f32), q: (f32, f32), k: f32) { let c = a(ui.skin.ink, k); ui.line(p, q, 1.0, c, c, 0.0, 0.0); }

fn oscilloscope(ui: &mut Ui, st: &State, r: Rect) {
    for i in 0..=4 { let y = r.y + r.h * i as f32 / 4.0; grid_line(ui, (r.x, y), (r.r(), y), if i == 2 { 0.14 } else { 0.05 }); }
    for i in 0..=8 { let x = r.x + r.w * i as f32 / 8.0; grid_line(ui, (x, r.y), (x, r.b()), 0.05); }
    let tr = &st.listen.trace;
    let pk = tr.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    // Quiet passages are magnified a little; the readout says by how much.
    let gain = ui.anim(id("osc-g", 0), (0.86 / pk.max(0.05)).clamp(1.0, 6.0), SLOW);
    let n = 512;
    let s = tr.len() / 2;
    for ch in 0..2 {
        let (c0, c1) = (pal(st, ch), mix(pal(st, ch), [1.0; 4], 0.55));
        let cy = r.cy();
        let pt = |i: usize| { let k = i * (s - 1) / n; (r.x + r.w * i as f32 / n as f32, cy - tr[k * 2 + ch] * gain * r.h * 0.46) };
        for i in 0..n {
            let f = i as f32 / n as f32;
            let ed = (f * 9.0).min((1.0 - f) * 9.0).min(1.0);
            ui.line(pt(i), pt(i + 1), 1.8, a(c1, ed * 0.92), a(c1, ed * 0.92), 0.0, 0.3);
            if i % 2 == 0 { ui.line(pt(i), pt((i + 2).min(n)), 7.0, a(c0, ed * 0.10), a(c0, ed * 0.10), 0.25, 0.9); }
        }
    }
    let rate = st.engine.now().rate.max(1) as f32;
    let c = ui.skin.ink3;
    ui.text(r.x, r.b() + 6.0, &format!("{:.1} ms   ×{gain:.1}", s as f32 / rate * 1000.0), MONO, c);
}

fn vectorscope(ui: &mut Ui, st: &State, r: Rect) {
    let d = r.w.min(r.h) * 0.96;
    let (cx, cy, h) = (r.cx(), r.cy(), d / 2.0);
    for (p, q) in [((cx - h, cy), (cx, cy - h)), ((cx, cy - h), (cx + h, cy)), ((cx + h, cy), (cx, cy + h)), ((cx, cy + h), (cx - h, cy))] { grid_line(ui, p, q, 0.12); }
    grid_line(ui, (cx, cy - h), (cx, cy + h), 0.06); grid_line(ui, (cx - h, cy), (cx + h, cy), 0.06);
    grid_line(ui, (cx - h / 2.0, cy - h / 2.0), (cx + h / 2.0, cy + h / 2.0), 0.05); grid_line(ui, (cx + h / 2.0, cy - h / 2.0), (cx - h / 2.0, cy + h / 2.0), 0.05);
    let c = ui.skin.ink3;
    ui.text_c(cx, cy - h - 20.0, "MONO", MONO, c); ui.text(cx - h / 2.0 - 26.0, cy - h / 2.0 - 16.0, "L", MONO, c); ui.text(cx + h / 2.0 + 16.0, cy - h / 2.0 - 16.0, "R", MONO, c);
    let w = &st.listen.wave;
    let n = 1500;
    let base = w.len() / 2 - n;
    let (c0, c1) = (pal(st, 1), mix(pal(st, 0), [1.0; 4], 0.5));
    let pt = |i: usize| { let (l, rr) = (w[(base + i) * 2], w[(base + i) * 2 + 1]); (cx + (rr - l) * h * 0.5, cy - (l + rr) * h * 0.5) };
    let mut p = pt(0);
    for i in 1..n {
        let q = pt(i);
        let age = i as f32 / n as f32;
        // Phosphor: slow strokes burn brighter than fast ones, and everything decays.
        let len = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt();
        let k = age * age * (0.75 / (1.0 + len * 0.045));
        ui.line(p, q, 1.5, a(mix(c0, c1, age), k), a(mix(c0, c1, age), k), 0.12, 0.85);
        p = q;
    }
    let b = rect(cx - 120.0, r.b() - 4.0, 240.0, 4.0);
    ui.fill(b, 2.0, a(ui.skin.ink, 0.10));
    let co = st.listen.corr.clamp(-1.0, 1.0);
    let (x0, x1) = (b.cx().min(b.cx() + co * 120.0), b.cx().max(b.cx() + co * 120.0));
    ui.fill(rect(x0, b.y, x1 - x0, 4.0), 2.0, if co < 0.0 { ui.skin.bad } else { ui.skin.ink });
    ui.text(b.r() + 12.0, b.y - 6.0, &format!("{co:+.2}"), MONO, c);
}

fn meters(ui: &mut Ui, st: &State, r: Rect) {
    let s = ui.skin;
    let w = ((r.w - 40.0) / 2.0).min(470.0);
    let h = (w * 0.60).min(r.h * 0.66);
    let x0 = r.cx() - w - 12.0;
    let y = r.cy() - h / 2.0 - 46.0;
    for ch in 0..2 {
        let b = rect(x0 + ch as f32 * (w + 24.0), y, w, h);
        ui.card(b, 20.0, a(s.ink, 0.045), 0.0);
        let g = pal(st, ch);
        ui.push_clip(b, 0.0);
        ui.glow(rect(b.cx() - w * 0.30, b.b() - h * 0.18, w * 0.60, h * 0.5), h * 0.25, 90.0, a(g, 0.14 + 0.22 * st.listen.level));
        ui.pop_clip();
        // Scale runs -30..+3 dB, 0 = -5 dBFS, so loud modern masters move the needle instead of pinning it.
        let (cx, cy, rad) = (b.cx(), b.b() + h * 0.10, h * 0.86);
        let ang = |db: f32| { let t = ((10f32.powf(db.clamp(-40.0, 3.0) / 20.0) - 0.0) / 1.4125).clamp(0.0, 1.0); (-0.80 + 1.60 * t.powf(0.80)) * 0.92 };
        let at = |db: f32, k: f32| { let t = ang(db); (cx + t.sin() * rad * k, cy - t.cos() * rad * k) };
        let turn = |x: f32| x / std::f32::consts::TAU;
        ui.arc((cx, cy), rad, turn(ang(-40.0)), turn(ang(0.0) - ang(-40.0)), 2.0, a(s.ink, 0.5));
        ui.arc((cx, cy), rad + 1.0, turn(ang(0.0)), turn(ang(3.0) - ang(0.0)), 4.5, s.bad);
        for db in [-20.0, -10.0, -7.0, -5.0, -3.0, -1.0, 0.0, 1.0, 2.0, 3.0] { let c = if db > 0.0 { s.bad } else { s.ink2 }; ui.line(at(db, 1.0), at(db, 0.94), 1.6, c, c, 0.0, 0.0); if ![-1.0, 1.0, 2.0].contains(&db) { let p = at(db, 1.085); ui.text_c(p.0, p.1 - 8.0, &if db > 0.0 { format!("+{db:.0}") } else { format!("{:.0}", db.abs()) }, MONO, c); } }
        let v = ui.anim(id("vu", ch as u64), ang(st.listen.vu[ch] + 5.0), Spring { response: 0.34, damp: 0.80 });
        let tip = (cx + v.sin() * rad * 1.0, cy - v.cos() * rad * 1.0);
        ui.push_clip(b, 0.0);
        let root = (cx + v.sin() * rad * 0.16, cy - v.cos() * rad * 0.16);
        ui.line((root.0 + 3.0, root.1 + 4.0), (tip.0 + 3.0, tip.1 + 4.0), 2.5, [0.0, 0.0, 0.0, 0.35], [0.0, 0.0, 0.0, 0.12], 0.0, 0.0);
        ui.line(root, tip, 2.0, s.ink, s.ink, 0.0, 0.0);
        ui.fill(rect(cx - 26.0, cy - 26.0, 52.0, 52.0), 26.0, s.raised);
        ui.pop_clip();
        ui.text(b.x + 18.0, b.y + 14.0, if ch == 0 { "LEFT" } else { "RIGHT" }, CAP, s.ink3);
        ui.text_c(b.cx(), b.b() - 58.0, "VU", style(Face::Title, 20.0), a(s.ink, 0.30));
        let hot = st.listen.pk[ch] > -0.3;
        ui.fill(rect(b.r() - 26.0, b.y + 16.0, 9.0, 9.0), 4.5, if hot { s.bad } else { a(s.ink, 0.12) });
        ui.text_r(b.r() - 36.0, b.y + 13.0, &if st.listen.pk[ch] <= -59.0 { "–".into() } else { format!("{:.1} dBFS", st.listen.pk[ch]) }, MONO, s.ink2);
    }
    let y = y + h + 34.0;
    let lu = |v: f32| if v <= -69.0 { "–".to_string() } else { format!("{v:.1}") };
    let an = st.now.and_then(|i| st.waves.get(&i));
    let cells = [("Momentary", lu(st.listen.momentary), "LUFS"), ("Short term", lu(st.listen.short_term), "LUFS"), ("Whole track", an.and_then(|x| x.lufs).map(|x| format!("{x:.1}")).unwrap_or("–".into()), "LUFS"), ("True peak", an.map(|x| format!("{:+.1}", 20.0 * x.peak.max(1e-6).log10())).unwrap_or("–".into()), "dBTP"), ("Reaches", an.map(|x| format!("{:.1}", x.bandwidth_hz as f32 / 1000.0)).unwrap_or("–".into()), "kHz")];
    let cw = (2.0 * w + 24.0) / 5.0;
    for (i, (l, v, u)) in cells.iter().enumerate() { let x = x0 + i as f32 * cw; section(ui, x, y, l); let n = ui.text(x, y + 18.0, v, style(Face::Title, 34.0).lead(1.2), s.ink); ui.text(x + n + 6.0, y + 38.0, u, MONO, s.ink3); }
}
