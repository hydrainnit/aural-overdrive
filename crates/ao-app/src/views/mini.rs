//! The mini player: a small capsule that floats above other windows and opens when the pointer arrives.
//! On a Mac it can also live in the notch.
use super::*;
use crate::gfx::Frame;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MiniCmd { Drag, Main, Close }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Notch { pub on: bool, /** width and height of the cut-out; zero width when the screen has none */ pub w: f32, pub h: f32 }

/// Closed and open sizes in logical pixels.
pub fn sizes(n: Notch) -> ((f32, f32), (f32, f32)) {
    if n.on { let h = n.h.max(32.0); ((if n.w > 0.0 { n.w + 148.0 } else { 260.0 }, h), (n.w.max(120.0) + 280.0, h + 146.0)) } else { ((304.0, 60.0), (384.0, 158.0)) }
}

fn spectrum(ui: &mut Ui, st: &State, r: Rect, n: usize) {
    let (c0, c1) = (pal(st, 0), pal(st, 1));
    let step = r.w / n as f32;
    for i in 0..n {
        let f = i as f32 / (n - 1) as f32;
        let b = 10 + (f * 190.0) as usize;
        let v = if st.playing() { st.listen.spec[b..b + 8].iter().fold(0.0f32, |m, x| m.max(*x)) } else { 0.0 };
        let h = (3.0 + v * v * (r.h - 3.0)).min(r.h);
        ui.fill(rect(r.x + i as f32 * step + 1.0, r.cy() - h / 2.0, step - 2.0, h), (step - 2.0) / 2.0, mix(c0, c1, f));
    }
}

/// How far the song has come, drawn along the capsule's own edge.
fn rim(ui: &mut Ui, r: Rect, rad: f32, f: f32, c: [f32; 4]) {
    let rad = rad.min(r.h / 2.0).min(r.w / 2.0);
    let (sw, sh, q) = (r.w - 2.0 * rad, r.h - 2.0 * rad, std::f32::consts::FRAC_PI_2 * rad);
    let total = 2.0 * (sw + sh) + 4.0 * q;
    let at = |d: f32| -> (f32, f32) {
        let mut d = d;
        let legs = [(sw / 2.0, 0), (q, 1), (sh, 2), (q, 3), (sw, 4), (q, 5), (sh, 6), (q, 7), (sw / 2.0 + 0.1, 8)];
        for (l, k) in legs {
            if d <= l || k == 8 {
                let t = if l > 0.0 { d / l } else { 0.0 }; let an = t * std::f32::consts::FRAC_PI_2; let (sn, cs) = an.sin_cos();
                return match k { 0 => (r.cx() + d, r.y), 1 => (r.r() - rad + sn * rad, r.y + rad - cs * rad), 2 => (r.r(), r.y + rad + d), 3 => (r.r() - rad + cs * rad, r.b() - rad + sn * rad), 4 => (r.r() - rad - d, r.b()), 5 => (r.x + rad - sn * rad, r.b() - rad + cs * rad), 6 => (r.x, r.b() - rad - d), 7 => (r.x + rad - cs * rad, r.y + rad - sn * rad), _ => (r.x + rad + d, r.y) };
            }
            d -= l;
        }
        (r.cx(), r.y)
    };
    // Straight runs need one stroke; corners need many short ones to look round.
    let end = total * f.clamp(0.0, 1.0);
    let mut d0 = 0.0;
    for (len, bend) in [(sw / 2.0, false), (q, true), (sh, false), (q, true), (sw, false), (q, true), (sh, false), (q, true), (sw / 2.0, false)] {
        let n = if bend { 16 } else { 1 };
        for i in 0..n { let (a, b) = (d0 + len * i as f32 / n as f32, d0 + len * (i + 1) as f32 / n as f32); if a >= end || len <= 0.0 { continue; } ui.line(at(a), at(b.min(end)), 2.0, c, c, 0.0, 0.0); }
        d0 += len;
    }
}

/// Where the closed capsule sits inside the window: its middle, measured from the window's, and whether it hangs
/// from the bottom edge because the card opened upwards. Keeping it there means it never jumps when the window changes size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anchor { pub dx: f32, pub up: bool }

/// Draw it. Returns what the window should do and whether it wants to be open.
pub fn draw(ui: &mut Ui, st: &mut State, notch: Notch, clear: bool, an: Anchor) -> (Frame, Vec<MiniCmd>, bool) {
    let mut cmd = vec![];
    let theme = skin::load(&st.set.skin);
    ui.skin = shell::dress(st, theme);
    // The notch is black, so whatever grows out of it is too.
    if notch.on { let d = shell::dress(st, skin::load("nightshift")); ui.skin = Skin { raised: [0.0, 0.0, 0.0, 1.0], bg: [0.0, 0.0, 0.0, 1.0], ..d }; }
    ui.surface = 0; ui.level = 2; ui.dl.layer = 1;
    let s = ui.skin;
    let (small, big) = sizes(notch);
    let pad = if clear && !notch.on { 10.0 } else { 0.0 };
    let full = rect(0.0, 0.0, ui.w, ui.h);
    let room = ui.w - 2.0 * pad;
    let (uw, uh) = (ui.w, ui.h);
    let place = move |k: f32, w: f32, h: f32| rect((uw - w) / 2.0 + (an.dx * (1.0 - k)).clamp(-(room - w).max(0.0) / 2.0, (room - w).max(0.0) / 2.0), if an.up { uh - pad - h } else { pad }, w, h);
    let size = move |k: f32| ((small.0 + (big.0 - small.0) * k).min(room), (small.1 + (big.1 - small.1) * k).min(uh - 2.0 * pad));
    // Only the capsule itself reacts, not the clear part of the window around it.
    let was = ui.anim_now(id("mini-open", 0)).clamp(0.0, 1.0);
    let want = if clear { let (w, h) = size(was); let r = place(was, w, h); r.pad(-4.0, if notch.on { -20.0 } else { -4.0 }, -4.0, -4.0).has(ui.inp.mouse) && (full.has(ui.inp.mouse) || notch.on) } else { full.has(ui.inp.mouse) };
    let stay = ui.anim(id("mini-open", 0), want as u8 as f32, if want { NAV } else { GLIDE }).clamp(0.0, 1.0);
    let (w, h) = size(stay);
    let r = if clear { place(stay, w, h) } else { full };
    st.more.mini_at = r;
    let rad = if !clear { 0.0 } else if notch.on { 14.0 + 12.0 * stay } else { 30.0 - 4.0 * stay };
    let body = if notch.on { rect(r.x, r.y - rad, r.w, r.h + rad) } else { r };
    if pad > 0.0 { ui.shadow(body, rad, 9.0, 3.0, 0.35); }
    let mut bg = s.raised; bg[3] = 1.0;
    ui.fill(body, rad, bg);
    if !notch.on { let c = a(s.ink, 0.10); ui.outline(body, rad, c, 1.0); }
    let Some(t) = st.now.and_then(|i| st.lib.get(i)).cloned() else {
        ui.text_c(r.cx(), r.y + small.1 / 2.0 - 8.0, "Nothing playing", BODY, s.ink2);
        if ui.button(id("mini-main", 0), r).clicked { cmd.push(MiniCmd::Main); }
        let f = shell::frame(ui, st, 0.0, theme);
        return (f, cmd, false);
    };
    let n = st.clock();
    let f = (n.secs / n.duration.max(0.1)) as f32;
    let c = pal(st, 0);
    if !notch.on { rim(ui, body.scale(1.0), rad.max(1.0), f, c); }
    let k = if st.set.reduce_motion { 0.0 } else { st.listen.kick };
    ui.push_clip(r, 0.0);
    // Closed: sleeve, title, sound.
    if stay < 0.99 {
        ui.fade = (1.0 - stay * 2.2).max(0.0);
        if ui.fade > 0.0 {
            let d = small.1 - if notch.on { 10.0 } else { 20.0 };
            let y = r.y + (small.1 - d) / 2.0;
            let ar = rect(r.x + if notch.on { 14.0 } else { 11.0 }, y, d, d);
            ui.art(art_key(&t), ar.scale(1.0 + 0.03 * k), if notch.on { 6.0 } else { d / 2.0 }, 1.0);
            let sw = if notch.on { 40.0 } else { 52.0 };
            if st.set.mini_vis { spectrum(ui, st, rect(r.r() - sw - 16.0, r.y + small.1 / 2.0 - d * 0.36, sw, d * 0.72), if notch.on { 8 } else { 10 }); }
            if notch.w == 0.0 {
                let x = ar.r() + 12.0; let tw = r.r() - sw - 28.0 - x;
                if notch.on { ui.text_in(x, r.y + small.1 / 2.0 - 8.5, tw, &t.title, style(Face::Semi, 12.5), s.ink); }
                else { ui.text_in(x, r.y + 13.0, tw, &t.title, style(Face::Semi, 13.5), s.ink); ui.text_in(x, r.y + 31.0, tw, &show_artists(&t.artist), style(Face::Text, 12.0), s.ink2); }
            }
        }
    }
    if stay > 0.02 {
        ui.fade = ((stay - 0.35) / 0.65).max(0.0);
        let top = r.y + if notch.on { notch.h.max(32.0) - 6.0 } else { 0.0 };
        let v = rect(r.cx() - big.0 / 2.0 + 16.0, top + 14.0, big.0 - 32.0, 146.0);
        let ar = rect(v.x, v.y, 74.0, 74.0);
        let q = ui.button(id("mini-art", 0), ar);
        ui.art(art_key(&t), ar.scale(1.0 + 0.015 * k), 13.0, 1.0);
        let h = ui.on(id("mini-art", 1), q.hover);
        if h > 0.01 { ui.fill(ar, 13.0, [0.0, 0.0, 0.0, 0.5 * h]); ui.icon(Icon::Expand, ar.cx(), ar.cy(), 22.0, [1.0, 1.0, 1.0, h]); }
        if q.clicked { cmd.push(MiniCmd::Main); }
        let x = ar.r() + 14.0;
        ui.text_in(x, v.y + 1.0, v.r() - x - 26.0, &t.title, style(Face::Title, 15.5), s.ink);
        ui.text_in(x, v.y + 23.0, v.r() - x - 26.0, &show_artists(&t.artist), style(Face::Text, 12.5), s.ink2);
        // The line being sung, or the sound itself.
        let line = st.lyrics.as_ref().and_then(|l| l.at(n.secs + 0.1).map(|i| l.lines[i].text.clone())).filter(|x| !x.is_empty());
        match line { Some(l) => { let e = ui.anim_from(id("mini-ly", ao_library::hash(&l)), 0.0, 1.0, SNAP).clamp(0.0, 1.0); ui.text_in(x, v.y + 49.0 + 5.0 * (1.0 - e), v.r() - x, &l, style(Face::Medium, 13.5), a(s.accent, e)); } None => if st.set.mini_vis { spectrum(ui, st, rect(x, v.y + 46.0, v.r() - x, 26.0), 34) } }
        if ui.icon_button(id("mini-x", 0), Icon::Close, v.r() - 8.0, v.y + 9.0, 13.0, false) { cmd.push(MiniCmd::Close); }
        let cy = v.y + 107.0;
        if ui.icon_button(id("mini-prev", 0), Icon::Prev, v.x + 12.0, cy, 18.0, false) { st.prev(); }
        play_disc(ui, st, id("mini-play", 0), v.x + 52.0, cy, 38.0);
        if ui.icon_button(id("mini-next", 0), Icon::Next, v.x + 92.0, cy, 18.0, false) { st.next(); }
        let liked = st.liked(t.id);
        if ui.icon_button(id("mini-like", 0), if liked { Icon::HeartOn } else { Icon::Heart }, v.r() - 12.0, cy, 17.0, false) { st.like(t.id); }
        wave(ui, st, id("mini-seek", 0), rect(v.x + 118.0, cy - 14.0, v.w - 118.0 - 38.0, 28.0), &t, n.secs, n.duration);
    }
    ui.pop_clip();
    ui.fade = 1.0;
    if ui.hot(r) { let d = ui.inp.notch.1 * 0.02 + ui.inp.scroll.1 * 0.002; if d != 0.0 { let v = (st.set.volume + d).clamp(0.0, 1.0); st.volume(v); } }
    if ui.inp.pressed && !ui.claimed && r.has(ui.inp.mouse) { if ui.inp.double { cmd.push(MiniCmd::Main); } else if !notch.on { cmd.push(MiniCmd::Drag); } }
    let f = shell::frame(ui, st, 0.0, theme);
    (f, cmd, want || stay > 0.02)
}
