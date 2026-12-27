//! Everything on screen.
mod browse;
mod home;
pub mod lyrics;
pub mod mini;
mod now;
mod scope;
mod settings;
pub mod shell;
mod sound;
pub use home::Map;
pub use scope::MODES;
pub use shell::{draw, WinCmd};
pub use settings::{SCENES, TABS as SET_TABS};
pub use shell::LAYOUTS;
pub fn ui_skins() -> Vec<&'static str> { skin::SKINS.iter().map(|s| s.0).collect() }
pub use sound::HEADS;

use crate::{state::*, ui::*};
use ao_library::{show_artists, Track, TrackId};

pub const DISPLAY: Style = style(Face::Condensed, 104.0).track(-0.005).lead(0.9);
pub const TITLE: Style = style(Face::Title, 24.0).lead(1.2);
pub const HEAD: Style = style(Face::Semi, 14.5);
pub const BODY: Style = style(Face::Text, 13.0);
pub const CAP: Style = style(Face::Semi, 10.5).track(0.08);
pub const MONO: Style = style(Face::Mono, 11.5);
pub use crate::gfx::text::Style;

pub fn clock(s: f64) -> String { let s = s.max(0.0) as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
pub fn span(s: f64) -> String { let m = (s / 60.0).round() as u64; if m >= 60 { format!("{} h {} min", m / 60, m % 60) } else { format!("{m} min") } }
pub fn pal(st: &State, i: usize) -> [f32; 4] { let c = st.pal.c[i % 4]; let m = c[0].max(c[1]).max(c[2]).max(0.3); [c[0] / m * 0.95, c[1] / m * 0.95, c[2] / m * 0.95, 1.0] }

/// Page content stops behind the player, so nothing trails out underneath it.
pub fn page_clip(ui: &mut Ui, st: &State, r: Rect) { let top = if cfg!(windows) { 36.0 } else { 0.0 }; let foot = if st.set.layout == 4 { 0.0 } else if st.now.is_some() || st.set.layout > 1 { (ui.foot - 74.0).max(0.0) } else { 0.0 }; ui.push_clip(rect(r.x - 14.0, top, r.w + 28.0, ui.h - top - foot), 0.0); }

/// Two cards beside each other, or one above the other when there is no room. Returns both and the height used.
pub fn pair(r: Rect, y: f32, ha: f32, hb: f32) -> (Rect, Rect, f32) {
    if r.w < 700.0 { return (rect(r.x, y, r.w, ha), rect(r.x, y + ha + 20.0, r.w, hb), ha + hb + 40.0); }
    let (w, h) = ((r.w - 20.0) / 2.0, ha.max(hb));
    (rect(r.x, y, w, h), rect(r.x + w + 20.0, y, w, h), h + 20.0)
}

pub fn section(ui: &mut Ui, x: f32, y: f32, label: &str) { let c = ui.skin.ink3; ui.text(x, y, &label.to_uppercase(), CAP, c); }

/// A row of choices, centred while it fits. When it does not, it scrolls and keeps the chosen one in the middle.
pub fn ribbon(ui: &mut Ui, k: &str, r: Rect, names: &[&str], sel: usize) -> Option<usize> {
    let ws: Vec<f32> = names.iter().map(|n| ui.t.width(n, style(Face::Medium, 12.0)) + 24.0).collect();
    let total = ws.iter().sum::<f32>() + (names.len() - 1) as f32 * 6.0;
    let mut hit = None;
    let mut x = if total <= r.w { r.cx() - total / 2.0 } else {
        let mid = ws[..sel].iter().sum::<f32>() + sel as f32 * 6.0 + ws[sel] / 2.0;
        let o = ui.anim(id(k, 999), (mid - r.w / 2.0).clamp(0.0, total - r.w), NAV);
        ui.push_clip(rect(r.x, r.y - 2.0, r.w, r.h + 4.0), 0.0);
        r.x - o
    };
    for (i, n) in names.iter().enumerate() {
        if x < r.r() && x + ws[i] > r.x {
            // Chips leaving the row fade instead of being cut.
            let old = ui.fade;
            if total > r.w { ui.fade *= (((x + ws[i] - r.x) / ws[i]).min((r.r() - x) / ws[i])).clamp(0.0, 1.0).powi(2); }
            if ui.chip(id(k, i as u64), x, r.y, n, i == sel).0 { hit = Some(i); }
            ui.fade = old;
        }
        x += ws[i] + 6.0;
    }
    if total > r.w { ui.pop_clip(); }
    hit
}

/// Three bouncing bars that follow the music.
pub fn bars(ui: &mut Ui, st: &State, cx: f32, cy: f32, h: f32) {
    let c = ui.skin.accent;
    for (i, v) in [st.listen.bass, st.listen.mid, st.listen.high].into_iter().enumerate() {
        let k = 0.18 + 0.82 * if st.playing() { v.clamp(0.0, 1.0) } else { 0.0 };
        ui.fill(rect(cx - 7.0 + i as f32 * 5.0, cy + h / 2.0 - h * k, 3.0, h * k), 1.5, c);
    }
}

#[derive(Clone, Copy)]
pub struct RowOpt { pub number: bool, pub album: bool, pub list: Option<u64> }
pub const ROW: f32 = 54.0;

/// One track line. `ids` is what plays when it is chosen.
pub fn row(ui: &mut Ui, st: &mut State, r: Rect, ids: &[TrackId], i: usize, o: RowOpt) {
    if !ui.visible(r) { return; }
    let lib = st.lib.clone();
    let Some(t) = lib.get(ids[i]) else { return };
    let k = id("row", t.id ^ (i as u64) << 1);
    let (heart, dots) = (rect(r.r() - 122.0, r.y, 30.0, r.h), rect(r.r() - 40.0, r.y, 34.0, r.h));
    let hit = ui.touch(k, r);
    let over = ui.hot(r);
    let h = ui.on(k ^ 1, over);
    let now = st.now == Some(t.id);
    let s = ui.skin;
    ui.fill(r, 12.0, a(s.ink, 0.065 * h + if now { 0.05 } else { 0.0 }));
    let mut x = r.x + 10.0;
    if o.number {
        if now { bars(ui, st, x + 14.0, r.cy(), 14.0); } else if over { ui.icon(Icon::Play, x + 14.0, r.cy(), 16.0, s.ink); }
        else { let n = if t.track_no > 0 { t.track_no } else { i as u32 + 1 }; ui.text_c(x + 14.0, r.cy() - 7.6, &n.to_string(), MONO, s.ink3); }
        x += 42.0;
    } else {
        let c = rect(x, r.cy() - 19.0, 38.0, 38.0);
        ui.art(art_key(t), c, 6.0, 1.0);
        if now || over {
            ui.fill(c, 6.0, [0.0, 0.0, 0.0, if now { 0.55 } else { 0.5 * h }]);
            if now && !over { bars(ui, st, c.cx(), c.cy(), 14.0); } else { ui.icon(if now && st.playing() { Icon::Pause } else { Icon::Play }, c.cx(), c.cy(), 17.0, [1.0, 1.0, 1.0, h.max(now as u8 as f32)]); }
        }
        x += 52.0;
    }
    let right = r.r() - 134.0;
    let fmt_w = 118.0;
    let wide = o.album && r.w > 760.0;
    let col = right - fmt_w - x;
    let tw = if wide { col * 0.56 } else { col };
    ui.text_in(x, r.cy() - 18.0, tw - 16.0, &t.title, HEAD, if now { s.accent } else { s.ink });
    ui.text_in(x, r.cy() + 1.5, tw - 16.0, &show_artists(&t.artist), BODY, s.ink2);
    if wide { ui.text_in(x + tw, r.cy() - 9.0, col - tw - 12.0, &t.album, BODY, s.ink3); }
    let f = t.format();
    ui.text_r(right - 8.0, r.cy() - 8.0, &f, MONO, if t.hires() { s.ink } else { s.ink3 });
    if st.more.here.contains(&t.id) { let fw = ui.t.width(&f, MONO); ui.icon(Icon::Save, right - 8.0 - fw - 14.0, r.cy(), 13.0, s.accent); }
    let liked = st.liked(t.id);
    if liked || h > 0.01 {
        let q = ui.button(k ^ 5, heart);
        ui.icon(if liked { Icon::HeartOn } else { Icon::Heart }, heart.cx(), heart.cy(), 17.0, a(if liked { s.accent } else if q.hover { s.ink } else { s.ink2 }, if liked { 1.0 } else { h }));
        if q.clicked { st.like(t.id); return; }
    }
    ui.text_r(r.r() - 46.0, r.cy() - 7.6, &clock(t.secs), MONO, s.ink2);
    if h > 0.01 {
        let q = ui.button(k ^ 6, dots);
        ui.icon(Icon::Dots, dots.cx(), dots.cy(), 16.0, a(if q.hover { s.ink } else { s.ink2 }, h));
        if q.clicked { st.menu = Some(Menu::Track { id: t.id, at: ui.inp.mouse, list: o.list }); return; }
    }
    if hit.right { st.menu = Some(Menu::Track { id: t.id, at: ui.inp.mouse, list: o.list }); }
    let on_art = rect(r.x, r.y, 56.0, r.h).has(ui.inp.mouse);
    if on_art && over { ui.cursor = Cursor::Hand; }
    if hit.double || (hit.clicked && on_art) { if now { st.toggle(); } else { st.play(ids, i); } }
}

/// Windowed list of rows starting at `y`; returns the height it takes.
pub fn rows(ui: &mut Ui, st: &mut State, x: f32, y: f32, w: f32, ids: &[TrackId], o: RowOpt) -> f32 {
    let c = ui.clip();
    let a = (((c.y - y) / ROW).floor().max(0.0) as usize).min(ids.len());
    let b = (((c.b() - y) / ROW).ceil().max(0.0) as usize).min(ids.len());
    for i in a..b { row(ui, st, rect(x, y + i as f32 * ROW, w, ROW - 2.0), ids, i, o); }
    ids.len() as f32 * ROW
}

/// Square cover with a caption. Returns (open, play).
pub fn tile(ui: &mut Ui, k: Id, x: f32, y: f32, w: f32, art: u64, title: &str, sub: &str, tag: Option<&str>, round: bool) -> (bool, bool) {
    let r = rect(x, y, w, w + 46.0);
    if !ui.visible(rect(x - 10.0, y - 10.0, w + 20.0, w + 66.0)) { return (false, false); }
    let q = ui.button(k, r);
    let over = ui.hot(r);
    let h = ui.on(k ^ 1, over);
    let p = ui.anim(k ^ 2, if q.held { 0.97 } else if over { 1.025 } else { 1.0 }, SURGE);
    let c = rect(x, y, w, w).scale(p);
    let c = rect(c.x, c.y - 3.0 * h, c.w, c.h);
    let rad = if round { c.w / 2.0 } else { 10.0 };
    let s = ui.skin;
    ui.shadow(c, rad, 14.0 + 12.0 * h, 6.0 + 6.0 * h, 0.30 + 0.18 * h);
    ui.art(art, c, rad, 1.0);
    if let Some(t) = tag { let tw = ui.t.width(t, style(Face::Mono, 10.0)); let b = rect(c.x + 8.0, c.y + 8.0, tw + 12.0, 19.0); ui.fill(b, 6.0, [0.0, 0.0, 0.0, 0.62]); ui.text(b.x + 6.0, b.y + 2.8, t, style(Face::Mono, 10.0), [1.0, 1.0, 1.0, 0.92]); }
    let mut play = false;
    if h > 0.01 && !round {
        let b = rect(c.r() - 50.0, c.b() - 50.0 + 8.0 * (1.0 - h), 40.0, 40.0);
        let z = ui.button(k ^ 7, b);
        ui.shadow(b, 20.0, 10.0, 3.0, 0.4 * h);
        ui.fill(b, 20.0, a(if z.hover { s.accent } else { s.ink }, h));
        ui.icon(Icon::Play, b.cx() + 1.0, b.cy(), 18.0, a(s.bg, h));
        play = z.clicked;
    }
    if round { let t = ui.t.fit(title, HEAD, w); ui.run(&t, x + (w - t.w) / 2.0, y + w + 10.0, s.ink, 1.0); ui.text_c(x + w / 2.0, y + w + 29.0, sub, BODY, s.ink3); }
    else { ui.text_in(x, y + w + 10.0, w, title, HEAD, s.ink); ui.text_in(x, y + w + 29.0, w, sub, BODY, s.ink2); }
    (q.clicked && !play, play)
}
pub fn tag_of(t: (u32, u32)) -> Option<String> { if t.0 == 1 { Some("DSD".into()) } else if t.1 > 48000 || t.0 > 16 { Some(format!("{}/{}", t.0, ao_library::short_rate(t.1))) } else { None } }

/// Waveform seek bar. Returns the time under the pointer when clicked or released.
pub fn wave(ui: &mut Ui, st: &mut State, k: Id, r: Rect, t: &Track, secs: f64, dur: f64) {
    let s = ui.skin;
    let q = ui.button(k, rect(r.x, r.y - 6.0, r.w, r.h + 12.0));
    let h = ui.on(k ^ 1, q.hover || q.held);
    let at = ((ui.inp.mouse.0 - r.x) / r.w).clamp(0.0, 1.0);
    let done = if q.held { at } else { (secs / dur.max(0.01)) as f32 }.clamp(0.0, 1.0);
    let n = (r.w / 4.0).floor().max(1.0) as usize;
    let step = r.w / n as f32;
    let an = st.waves.get(&t.id).cloned();
    let rise = ui.anim_from(id("wave", t.id ^ an.is_some() as u64), 0.0, 1.0, SLOW);
    for i in 0..n {
        let f = (i as f32 + 0.5) / n as f32;
        let (mut amp, mut br) = (0.0f32, 0.0f32);
        if let Some(w) = &an {
            let (x0, x1) = (i * w.wave.len() / n, ((i + 1) * w.wave.len() / n).max(i * w.wave.len() / n + 1));
            for b in &w.wave[x0..x1.min(w.wave.len())] { amp = amp.max(b.0 as f32 / 255.0); br = br.max(b.1 as f32 / 255.0); }
            amp = amp.powf(1.7) * ((rise * 1.6 - f * 0.6).clamp(0.0, 1.0));
        }
        let near = (1.0 - ((f - done).abs() * r.w / 26.0)).clamp(0.0, 1.0);
        let live = if st.playing() { near * near * st.listen.kick * 0.35 } else { 0.0 };
        let bh = (2.0 + (r.h - 2.0) * (amp * (0.92 + 0.08 * h) + live)).min(r.h);
        let on = ((done * r.w - i as f32 * step) / step).clamp(0.0, 1.0);
        let ahead = q.hover && f <= at;
        let base = a(s.ink, if ahead { 0.42 } else { 0.18 + 0.10 * br });
        let lit = mix(s.accent, [1.0, 1.0, 1.0, 1.0], if s.light { 0.0 } else { br * 0.25 });
        ui.fill(rect(r.x + i as f32 * step, r.cy() - bh / 2.0, (step - 1.6).max(1.4), bh), 1.2, mix(base, lit, on));
    }
    if h > 0.01 {
        let l = clock(at as f64 * dur);
        let w = ui.t.width(&l, MONO) + 16.0;
        let b = rect((r.x + at * r.w - w / 2.0).min(r.r() - w).max(r.x), r.y - 28.0, w, 22.0);
        ui.fill(b, 7.0, a(s.raised, 0.96 * h));
        ui.text(b.x + 8.0, b.y + 3.4, &l, MONO, a(s.ink, h));
    }
    if q.clicked || (q.held && ui.inp.released) { st.engine.seek(at as f64 * dur); }
}

/// Play/pause disc shared by the dock and the full player.
pub fn play_disc(ui: &mut Ui, st: &mut State, k: Id, cx: f32, cy: f32, d: f32) {
    let r = rect(cx - d / 2.0, cy - d / 2.0, d, d);
    let q = ui.button(k, r);
    let s = ui.skin;
    let h = ui.on(k ^ 1, q.hover);
    let p = ui.anim(k ^ 2, if q.held { 0.90 } else { 1.0 + 0.05 * h }, SURGE);
    let pl = st.playing();
    let g = if pl { st.listen.kick } else { 0.0 };
    if !s.light { ui.glow(r.scale(p * (1.0 + g * 0.10)), d / 2.0, 16.0, a(s.accent, 0.10 + 0.22 * g)); }
    ui.fill(r.scale(p), d / 2.0, s.accent);
    let m = ui.anim(k ^ 3, pl as u8 as f32, SNAP).clamp(0.0, 1.0);
    ui.icon(Icon::Play, cx + d * 0.025, cy, d * 0.48, a(s.on_accent, 1.0 - m));
    ui.icon(Icon::Pause, cx, cy, d * 0.46, a(s.on_accent, m));
    if q.clicked { st.toggle(); }
}

/// Small honest badge: what the signal path is doing. Centred on `cx`.
pub fn verdict(ui: &mut Ui, st: &State, k: Id, cx: f32, y: f32) -> Option<Rect> {
    let p = st.status.path.as_ref()?;
    let s = ui.skin;
    let (c, l) = match p.verdict { ao_engine::Verdict::BitPerfect => (s.good, "BIT-PERFECT"), ao_engine::Verdict::Untouched => (s.eligible, "UNTOUCHED"), ao_engine::Verdict::Processed => (s.warn, "PROCESSED") };
    let st2 = style(Face::Mono, 10.0).track(0.04);
    let w = ui.t.width(l, st2) + 28.0;
    let r = rect(cx - w / 2.0, y, w, 22.0);
    let q = ui.touch(k, r);
    let h = ui.on(k ^ 7, q.hover);
    ui.fill(r, 11.0, a(c, 0.11 + 0.10 * h));
    ui.fill(rect(r.x + 9.0, r.cy() - 3.0, 6.0, 6.0), 3.0, c);
    ui.text(r.x + 20.0, r.y + 4.4, l, st2, c);
    Some(r)
}
