//! Six ways to show the words. All of them read the same timed lines; none draws anything behind the type,
//! so letters stay clean on any artwork.
use super::*;
use ao_library::lyrics::{Line, Lyrics};
use crate::gfx::text::Shaped;
use std::rc::Rc;

pub const STYLES: [(&str, &str); 6] = [("Surge", "Each word lands as it is sung"), ("Cascade", "Lines ripple past, one by one"), ("Spectrum", "Letters rise with the sound beneath them"), ("Waveform", "Words ride the live waveform"), ("Orbit", "Lines circle the sleeve"), ("Subtitle", "Quiet words under your visualizer")];

pub fn draw(ui: &mut Ui, st: &mut State, style_no: usize, l: &Lyrics, r: Rect, secs: f64) {
    if !l.synced { cascade(ui, st, l, r.pad(r.w * 0.18, 0.0, r.w * 0.18, 0.0), secs, 34.0); return; }
    match style_no {
        0 => surge(ui, st, l, r, secs), 2 => spectrum(ui, st, l, r, secs), 3 => waveform(ui, st, l, r, secs), 4 => orbit(ui, st, l, r, secs), 5 => subtitle(ui, st, l, r, secs),
        _ => { let k = st.set.lyric_size; cascade(ui, st, l, r.pad(r.w * 0.14, 0.0, r.w * 0.10, 0.0), secs, (r.h * 0.075).clamp(32.0, 74.0) * k) }
    }
}

/// Which side a singer stands on when a song has more than one: 0 left, 1 right.
fn side(l: &Lyrics, x: &Line) -> f32 {
    let Some(v) = &x.voice else { return 0.0 };
    let first = l.lines.iter().find_map(|x| x.voice.as_ref());
    if first == Some(v) { 0.0 } else { 1.0 }
}
fn duet(l: &Lyrics) -> bool { l.lines.iter().any(|x| side(l, x) > 0.0) }

/// Byte range and time of each timed word.
fn spans(x: &Line) -> Vec<(usize, usize, f64, f64)> {
    let mut at = 0usize;
    x.words.iter().map(|w| { let t = w.text.trim(); let i = x.text.get(at..).and_then(|s| s.find(t)).map(|p| p + at).unwrap_or(at); at = i + t.len(); (i, at, w.at, w.end) }).collect()
}
struct Tok { text: String, at: usize, gap: bool, t: f64 }
fn wide(c: char) -> bool { (0x2E80..0xE000).contains(&(c as u32)) || (0xF900..0xFB00).contains(&(c as u32)) || (0xFF00..0xFFF0).contains(&(c as u32)) }
/// Words, or single characters where a script does not put spaces between words.
fn toks(x: &Line) -> Vec<Tok> {
    let sp = spans(x);
    let mut v: Vec<Tok> = vec![];
    for w in x.text.split_whitespace() {
        let at = w.as_ptr() as usize - x.text.as_ptr() as usize;
        if w.chars().any(wide) { for (i, c) in w.char_indices() { v.push(Tok { text: c.to_string(), at: at + i, gap: false, t: 0.0 }); } if let Some(t) = v.last_mut() { t.gap = true; } }
        else { v.push(Tok { text: w.to_uppercase(), at, gap: true, t: 0.0 }); }
    }
    let n = v.len().max(1);
    let step = ((x.end - x.at).max(0.4) * 0.55 / n as f64).min(0.16);
    for (i, t) in v.iter_mut().enumerate() { t.t = sp.iter().find(|s| t.at >= s.0 && t.at < s.1.max(s.0 + 1)).map(|s| s.2 + (s.3 - s.2) * (t.at - s.0) as f64 / (s.1 - s.0).max(1) as f64).unwrap_or(x.at + i as f64 * step); }
    v
}

/// Small readings above the characters they belong to.
fn ruby(ui: &mut Ui, x: &Line, run: &Rc<Shaped>, px: f32, py: f32, sc: f32, size: f32, c: [f32; 4]) {
    for (b0, b1, t) in &x.ruby {
        let (mut x0, mut x1, mut y) = (f32::MAX, 0.0f32, 0.0);
        for g in run.glyphs.iter().filter(|g| (g.at as usize) >= *b0 && (g.at as usize) < *b1) { if x0 == f32::MAX { y = g.y; } if g.y == y { x0 = x0.min(g.x); x1 = x1.max(g.x + g.w); } }
        if x0 == f32::MAX { continue; }
        // Glyph y is the baseline; readings sit just above the tall characters.
        ui.text_c(px + (x0 + x1) * 0.5 * sc, py + (y - size * 1.24) * sc, t, style(Face::Medium, (size * 0.30).max(10.0)).lead(1.0), c);
    }
}
fn has_ruby(st: &State, l: &Lyrics) -> bool { st.set.ruby && l.lines.iter().any(|x| !x.ruby.is_empty()) }

/// Fills word by word when the file carries word timings, and lights whole when it does not.
fn sung(ui: &mut Ui, x: &Line, run: &Rc<Shaped>, px: f32, py: f32, sc: f32, secs: f64, on: f32, lit: [f32; 4], dim: [f32; 4]) {
    if x.words.is_empty() || on < 0.02 { ui.run_with(run, px, py, sc, false, |_, _| Some((lit, None))); return; }
    let sp = spans(x);
    // A word can wrap, so its extent is kept per line.
    let which: Vec<Option<usize>> = run.glyphs.iter().map(|g| sp.iter().position(|s| (g.at as usize) >= s.0 && (g.at as usize) < s.1)).collect();
    let mut ext = vec![(f32::MAX, 0f32); sp.len()];
    for (g, w) in run.glyphs.iter().zip(&which) { if let Some(w) = w { ext[*w].0 = ext[*w].0.min(g.x); ext[*w].1 = ext[*w].1.max(g.x + g.w); } }
    ui.run_with(run, px, py, sc, false, |n, _| {
        let Some(w) = which[n] else { return Some((lit, None)) };
        let (_, _, a0, a1) = sp[w];
        let f = ((secs - a0) / (a1 - a0).max(0.05)) as f32;
        let (e0, e1) = ext[w];
        Some(if f <= 0.0 { (dim, None) } else if f >= 1.1 { (lit, None) } else { (dim, Some((lit, px + (e0 + (e1 - e0) * f) * sc, 7.0))) })
    });
}

/// Three dots that fill through an instrumental break.
fn dots(ui: &mut Ui, st: &State, x: f32, y: f32, l: &Line, secs: f64, on: f32) {
    let f = ((secs - l.at) / (l.end - l.at)).clamp(0.0, 1.0) as f32;
    let c = ui.skin.ink;
    for i in 0..3 { let k = (f * 3.0 - i as f32).clamp(0.0, 1.0); let d = 11.0 + 3.0 * st.listen.kick * k; ui.fill(rect(x + i as f32 * 24.0 - d / 2.0, y - d / 2.0, d, d), d / 2.0, a(c, on * (0.2 + 0.8 * k))); }
}
/// Before the first line, or in a break: something to show instead of words. True when it handled the moment.
fn waiting(ui: &mut Ui, st: &State, l: &Lyrics, i: Option<usize>, r: Rect, secs: f64) -> bool {
    let c = ui.skin.ink;
    match i {
        None => { if let Some(f) = l.lines.iter().find(|x| !x.text.is_empty()) { let left = f.at - secs; let z = ui.t.fit(&f.text, style(Face::Title, 24.0), r.w * 0.8); ui.run(&z, r.cx() - z.w / 2.0, r.cy() - 14.0, a(c, 0.42), 1.0); if left > 2.0 { ui.text_c(r.cx(), r.cy() + 26.0, &format!("in {left:.0} s"), MONO, a(c, 0.42)); } } true }
        Some(i) if l.lines[i].text.is_empty() => { let x = &l.lines[i]; if x.end - x.at > 3.0 { dots(ui, st, r.cx() - 24.0, r.cy(), x, secs, 1.0); } true }
        _ => false,
    }
}
fn upcoming(ui: &mut Ui, l: &Lyrics, i: usize, cx: f32, y: f32, w: f32) {
    let s = ui.skin;
    if let Some(n) = l.lines.get(i + 1).filter(|n| !n.text.is_empty()) { let k = ui.anim_from(id("ly-next", i as u64), 0.0, 1.0, GLIDE).clamp(0.0, 1.0); let z = ui.t.fit(&n.text, style(Face::Medium, 17.0), w); ui.run(&z, cx - z.w / 2.0, y + 10.0 * (1.0 - k), a(s.ink, 0.42 * k), 1.0); }
}
fn sub(ui: &mut Ui, st: &State, x: &Line, cx: f32, y: f32, w: f32, al: f32) { if let (Some(t), true) = (&x.sub, st.set.translate) { let c = ui.skin.ink2; let z = ui.t.fit(t, style(Face::Medium, 20.0), w); ui.run(&z, cx - z.w / 2.0, y, a(c, al), 1.0); } }

/// Scrolling lyrics. Each line rides its own spring, so a change ripples outward from the line being sung.
pub fn cascade(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64, size: f32) {
    let s = ui.skin;
    if !l.synced {
        let st2 = style(Face::Title, 21.0 * st.set.lyric_size).lead(1.5);
        let runs: Vec<_> = l.lines.iter().map(|x| ui.t.shape(if x.text.is_empty() { " " } else { &x.text }, st2, Some(r.w - 16.0))).collect();
        let total: f32 = runs.iter().map(|x| x.h).sum();
        ui.push_clip(r, 60.0);
        let o = ui.scroll(id("ly-plain", st.now.unwrap_or(0)), r, total + 140.0);
        let mut y = r.y + 70.0 - o;
        for x in &runs { ui.run(x, r.x, y, a(s.ink, 0.86), 1.0); y += x.h; }
        ui.pop_clip();
        return;
    }
    let size = size.round();
    let tag = st.now.unwrap_or(0);
    let cur = l.at(secs + 0.12);
    let rb = has_ruby(st, l);
    let st2 = style(Face::Stage, size).track(-0.012).lead(if rb { 1.55 } else { 1.16 });
    let gap = size * 0.62;
    let tr = style(Face::Medium, (size * 0.48).round());
    let two = duet(l);
    let w = if two { r.w * 0.80 } else { r.w };
    let show_sub = st.set.translate;
    let hs: Vec<f32> = l.lines.iter().map(|x| if x.text.is_empty() { size * 0.8 } else { ui.t.shape(&x.text, st2, Some(w)).h + x.sub.as_ref().filter(|_| show_sub).map(|t| ui.t.shape(t, tr, Some(w)).h + 4.0).unwrap_or(0.0) }).collect();
    let mut tops = Vec::with_capacity(hs.len());
    let mut y = 0.0;
    for h in &hs { tops.push(y); y += h + gap; }
    // Browsing by hand holds for a few seconds, then the song takes over again.
    let hk = id("ly-hand", tag);
    let d = ui.inp.scroll.1 + ui.inp.notch.1 * 70.0;
    if ui.hot(r) && d != 0.0 { st.hand.0 -= d; st.hand.1 = ui.time; }
    if ui.time - st.hand.1 > 3.5 { st.hand.0 = 0.0; }
    let hand = ui.anim(hk, st.hand.0, SNAP);
    let browsing = st.hand.0 != 0.0;
    let ci = cur.unwrap_or(0);
    let anchor = r.y + r.h * 0.36 - tops.get(ci).copied().unwrap_or(0.0) + if cur.is_none() { size } else { 0.0 };
    ui.push_clip(r.pad(-30.0, 0.0, -10.0, 0.0), 90.0);
    for (i, x) in l.lines.iter().enumerate() {
        let far = i as f32 - ci as f32;
        let goal = anchor + tops[i];
        if goal - hand > r.b() + 500.0 || goal - hand + hs[i] < r.y - 500.0 { continue; }
        let k = id("ly", tag ^ ((i as u64) << 20) ^ size as u64);
        let y = ui.anim(k, goal, Spring { response: 0.50 + 0.055 * far.clamp(-2.0, 7.0).max(0.0), damp: 0.88 }) - hand;
        let on = ui.anim(k ^ 1, (cur == Some(i)) as u8 as f32, GLIDE).clamp(0.0, 1.0);
        let run = ui.t.shape(&x.text, st2, Some(w));
        let px = r.x + if two { side(l, x) * (r.w - run.w) } else { 0.0 };
        if x.text.is_empty() { if cur == Some(i) && x.end - x.at > 3.0 { dots(ui, st, r.x + 8.0, y + size * 0.4, x, secs, on); } continue; }
        let b = rect(px - 14.0, y - 8.0, run.w.max(120.0) + 28.0, hs[i] + 14.0);
        let q = ui.button(k ^ 2, b);
        let h = ui.on(k ^ 3, q.hover);
        ui.fill(b, 14.0, a(s.ink, 0.06 * h));
        if q.clicked { st.engine.seek(x.at); st.hand.0 = 0.0; }
        let dim = if browsing { 0.62 } else { (0.44 - 0.055 * far.abs()).max(0.10) };
        let al = dim + (1.0 - dim) * on + 0.2 * h * (1.0 - on);
        let sc = 0.955 + 0.045 * on;
        let px = px + if two { side(l, x) * run.w * (1.0 - sc) } else { 0.0 };
        sung(ui, x, &run, px, y, sc, secs, on, a(s.ink, al), a(s.ink, dim.max(0.34)));
        if rb { ruby(ui, x, &run, px, y, sc, size, a(s.ink2, al)); }
        if let (Some(t), true) = (&x.sub, show_sub) { let z = ui.t.shape(t, tr, Some(w)); let zx = r.x + if two { side(l, x) * (r.w - z.w) } else { 0.0 }; ui.run_with(&z, zx, y + run.h * sc + 4.0, sc, false, |_, _| Some((a(s.ink2, al * 0.8), None))); }
    }
    ui.pop_clip();
}

/// Kinetic type: the line being sung fills the room, each word landing in turn.
fn surge(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let now = secs + 0.10;
    let i = l.at(now);
    if waiting(ui, st, l, i, r, secs) { return; }
    let i = i.unwrap();
    // The outgoing line is gone before the new one has settled, so two lines never pile up.
    for back in [1usize, 0] {
        let Some(j) = i.checked_sub(back) else { continue };
        let x = &l.lines[j];
        if x.text.is_empty() { continue; }
        let gone = if back == 1 { ((now - l.lines[i].at) / 0.13).clamp(0.0, 1.0) as f32 } else { 0.0 };
        if gone >= 1.0 { continue; }
        let words = toks(x);
        let rb = st.set.ruby && !x.ruby.is_empty();
        let mut size = (168.0f32 * st.set.lyric_size).min(r.h * 0.42);
        let (rowsv, face) = loop {
            let f = style(Face::Condensed, size).lead(0.92);
            let sp = size * 0.20;
            let (mut rows, mut cur, mut cw): (Vec<(Vec<(usize, f32)>, f32)>, Vec<(usize, f32)>, f32) = (vec![], vec![], 0.0);
            let mut over = false;
            for (k, w) in words.iter().enumerate() { let ww = ui.t.width(&w.text, f); over |= ww > r.w; if cw + ww > r.w && !cur.is_empty() { rows.push((std::mem::take(&mut cur), cw - sp)); cw = 0.0; } cur.push((k, cw)); cw += ww + if w.gap { sp } else { 0.0 }; }
            rows.push((cur, cw - sp));
            if (!over && rows.len() as f32 * size * 0.92 <= r.h * 0.74 && rows.len() <= 4) || size <= 34.0 { break (rows, f); }
            size = (size * 0.92).round();
        };
        let lh = size * if rb { 1.28 } else { 0.92 };
        let top = r.cy() - rowsv.len() as f32 * lh / 2.0;
        for (ri, (row, w)) in rowsv.iter().enumerate() {
            for (k, wx) in row {
                let at = words[*k].t;
                let key = id("kin", (j as u64) << 16 ^ *k as u64 ^ st.now.unwrap_or(0));
                let e = ui.anim_from(key, 0.0, (now >= at) as u8 as f32, Spring { response: 0.42, damp: 0.68 });
                let vis = e.clamp(0.0, 1.0) * (1.0 - gone);
                if vis < 0.01 { continue; }
                let sc = (0.80 + 0.20 * e) * (1.0 + if st.set.reduce_motion { 0.0 } else { 0.022 * st.listen.kick });
                let run = ui.t.shape(&words[*k].text, face, None);
                let px = r.cx() - w / 2.0 + wx + run.w * (1.0 - sc) / 2.0;
                let py = top + ri as f32 * lh + lh * 0.55 * (1.0 - e) + lh * (1.0 - sc) / 2.0;
                // The newest word carries the artwork's colour, then cools to ink.
                let heat = (1.0 - ((secs - at) as f32 / 0.7)).clamp(0.0, 1.0);
                let c = mix(s.ink, pal(st, 0), heat * 0.75);
                ui.run_with(&run, px, py, sc, false, |_, _| Some((a(c, vis), None)));
                if let Some((_, b1, t)) = x.ruby.iter().find(|q| rb && q.0 == words[*k].at) {
                    let span = row.iter().filter(|(m, _)| words[*m].at >= words[*k].at && words[*m].at < *b1).count() as f32;
                    ui.text_c(px + run.w * sc * span / 2.0, py - size * 0.22, t, style(Face::Medium, size * 0.24).lead(1.0), a(s.ink2, vis));
                }
            }
        }
        if back == 0 { sub(ui, st, x, r.cx(), top + rowsv.len() as f32 * lh + 22.0, r.w * 0.9, 1.0); }
    }
    upcoming(ui, l, i, r.cx(), r.b() - 34.0, r.w * 0.8);
}

/// Largest size at which a line fits in `rows` rows.
fn fitted(ui: &mut Ui, t: &str, f: Face, max: f32, w: f32, rows: usize, lead: f32) -> (Rc<Shaped>, f32) {
    let mut size = max.round();
    loop { let z = ui.t.shape(t, style(f, size).lead(lead), Some(w)); let long = t.split_whitespace().filter(|v| !v.chars().any(wide)).map(|v| ui.t.width(v, style(f, size))).fold(0.0, f32::max); if (z.lines <= rows && long <= w) || size <= 22.0 { return (z, size); } size = (size * 0.93).floor(); }
}
/// x offset that centres each wrapped line of a run.
fn centring(run: &Shaped) -> Vec<f32> {
    let mut out = vec![0.0; run.glyphs.len()];
    let mut i = 0;
    while i < run.glyphs.len() { let y = run.glyphs[i].y; let mut j = i; let mut w = 0.0f32; while j < run.glyphs.len() && run.glyphs[j].y == y { w = w.max(run.glyphs[j].x + run.glyphs[j].w); j += 1; } for o in &mut out[i..j] { *o = (run.w - w) / 2.0; } i = j; }
    out
}
fn centred(run: &Rc<Shaped>) -> Rc<Shaped> { let o = centring(run); Rc::new(Shaped { glyphs: run.glyphs.iter().zip(o).map(|(g, d)| { let mut g = *g; g.x += d; g }).collect(), w: run.w, h: run.h, lines: run.lines }) }

/// Every letter stands on its own part of the spectrum: low notes lift the start of the line, high ones the end.
fn spectrum(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let i = l.at(secs + 0.1);
    if waiting(ui, st, l, i, r, secs) { return; }
    let i = i.unwrap();
    let x = &l.lines[i];
    let (run, size) = fitted(ui, &x.text, Face::Stage, 104.0 * st.set.lyric_size, r.w * 0.94, 3, 1.34);
    let run = centred(&run);
    let e = ui.anim_from(id("sp-in", i as u64 ^ st.now.unwrap_or(0)), 0.0, 1.0, SNAP).clamp(0.0, 1.0);
    let (px, py) = (r.cx() - run.w / 2.0, r.cy() - run.h / 2.0);
    let still = st.set.reduce_motion;
    let sp = st.listen.spec;
    let warm = [pal(st, 0), pal(st, 1), pal(st, 2)];
    let words = spans(x);
    let at: Vec<usize> = run.glyphs.iter().map(|g| g.at as usize).collect();
    ui.run_free(&run, px, py, |n, gx| {
        let f = (gx / run.w.max(1.0)).clamp(0.0, 1.0);
        let b = 10.0 + f * 190.0;
        let v = (sp[b as usize] * (1.0 - b.fract()) + sp[b as usize + 1] * b.fract()) * if still { 0.0 } else { 1.0 };
        let v = v * v;
        let hue = mix(mix(warm[0], warm[1], (f * 2.0).min(1.0)), warm[2], (f * 2.0 - 1.0).max(0.0));
        let done = words.iter().find(|w| at[n] >= w.0 && at[n] < w.1).map(|w| (((secs - w.2) / (w.3 - w.2).max(0.08)) as f32).clamp(0.0, 1.0)).unwrap_or(1.0);
        let c = mix(s.ink, hue, (v * 1.4).min(0.85));
        (a(c, e * (0.36 + 0.64 * done)), -v * size * 0.34 + 16.0 * (1.0 - e), 1.0 + v * 0.10)
    });
    if st.set.ruby { ruby(ui, x, &run, px, py, 1.0, size, a(s.ink2, e)); }
    sub(ui, st, x, r.cx(), py + run.h + 18.0, r.w * 0.9, e);
    upcoming(ui, l, i, r.cx(), r.b() - 34.0, r.w * 0.8);
}

/// The line sits on the oscilloscope trace and moves with it.
fn waveform(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let tr = &st.listen.trace;
    let n = 160usize;
    let half = tr.len() / 2;
    // A smoothed copy: the trace itself is too quick to read words from.
    let mut pts = vec![0f32; n + 1];
    for (k, p) in pts.iter_mut().enumerate() { let c = k * (half - 65) / n; *p = (c..c + 64).map(|q| tr[q * 2] + tr[q * 2 + 1]).sum::<f32>() / 128.0; }
    for _ in 0..3 { let src = pts.clone(); for k in 0..=n { let (a, b) = (k.saturating_sub(7), (k + 7).min(n)); pts[k] = src[a..=b].iter().sum::<f32>() / (b - a + 1) as f32; } }
    let amp = r.h * if st.set.reduce_motion { 0.0 } else { 0.50 };
    let sm: Vec<f32> = pts.iter().enumerate().map(|(k, v)| ui.anim(id("wv", k as u64), (v * amp).clamp(-r.h * 0.12, r.h * 0.12), Spring { response: 0.20, damp: 1.0 })).collect();
    let base = r.cy() + 34.0;
    let yat = |f: f32| { let p = f.clamp(0.0, 0.9999) * n as f32; let k = p as usize; sm[k] + (sm[k + 1] - sm[k]) * p.fract() };
    let (c0, c1) = (pal(st, 0), pal(st, 1));
    for k in 0..n { let (f, g) = (k as f32 / n as f32, (k + 1) as f32 / n as f32); let fade = |f: f32| (f * 6.0).min((1.0 - f) * 6.0).min(1.0); ui.line((r.x + r.w * f, base + sm[k]), (r.x + r.w * g, base + sm[k + 1]), 3.0, a(mix(c0, c1, f), 0.9 * fade(f)), a(mix(c0, c1, g), 0.9 * fade(g)), 0.0, 0.0); }
    let i = l.at(secs + 0.1);
    if waiting(ui, st, l, i, rect(r.x, r.y - 90.0, r.w, r.h), secs) { return; }
    let i = i.unwrap();
    let x = &l.lines[i];
    let (run, size) = fitted(ui, &x.text, Face::Stage, 88.0 * st.set.lyric_size, r.w * 0.88, 2, 1.2);
    let run = centred(&run);
    let e = ui.anim_from(id("wv-in", i as u64 ^ st.now.unwrap_or(0)), 0.0, 1.0, SNAP).clamp(0.0, 1.0);
    let (px, py) = (r.cx() - run.w / 2.0, base - 34.0 - run.h);
    let words = spans(x);
    let at: Vec<usize> = run.glyphs.iter().map(|g| g.at as usize).collect();
    ui.run_free(&run, px, py, |n, gx| {
        let done = words.iter().find(|w| at[n] >= w.0 && at[n] < w.1).map(|w| (((secs - w.2) / (w.3 - w.2).max(0.08)) as f32).clamp(0.0, 1.0)).unwrap_or(1.0);
        (a(s.ink, e * (0.36 + 0.64 * done)), yat((px + gx - r.x) / r.w) + 14.0 * (1.0 - e), 1.0)
    });
    if st.set.ruby && !x.ruby.is_empty() { ruby(ui, x, &run, px, py, 1.0, size, a(s.ink2, e)); }
    sub(ui, st, x, r.cx(), base + r.h * 0.20, r.w * 0.9, e);
    upcoming(ui, l, i, r.cx(), r.b() - 34.0, r.w * 0.8);
}

/// Lines travel around the turning sleeve: the one being sung at the top, the next already on its way.
fn orbit(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let rad = (r.h * 0.33).min(r.w * 0.30);
    let (cx, cy) = (r.cx(), r.cy() + r.h * 0.06);
    let k = if st.set.reduce_motion { 0.0 } else { st.listen.kick };
    let d = rad * 1.52;
    let m = ui.anim(id("hero", 0), st.hero_slot as f32, Spring { response: 1.1, damp: 1.0 }).clamp(0.0, 1.0);
    let c = rect(cx - d / 2.0, cy - d / 2.0, d, d).scale(1.0 + 0.014 * k);
    ui.hero(c, d / 2.0, (0.0, 0.0), m, 1.0);
    // Sixty-four short rays carry the spectrum around the sleeve.
    for q in 0..64 { let f = q as f32 / 64.0; let v = st.listen.spec[(8.0 + (1.0 - (f * 2.0 - 1.0).abs()) * 200.0) as usize]; let an = f * std::f32::consts::TAU; let (r0, r1) = (d * 0.525, d * 0.525 + 3.0 + v * rad * 0.15); ui.line((cx + an.sin() * r0, cy - an.cos() * r0), (cx + an.sin() * r1, cy - an.cos() * r1), 2.2, a(pal(st, 0), 0.75), a(pal(st, 1), 0.75), 0.0, 0.0); }
    let i = l.at(secs + 0.1);
    let ring = rad + 14.0;
    let ci = i.map(|x| x as i64).unwrap_or(-1);
    let mut size = 50.0 * st.set.lyric_size;
    for j in (ci - 1).max(0)..(ci + 2).min(l.lines.len() as i64) {
        let x = &l.lines[j as usize];
        if x.text.is_empty() { if j == ci { dots(ui, st, cx - 24.0, cy - ring - 26.0, x, secs, 1.0); } continue; }
        // The longest line still leaves a gap at the bottom of the circle.
        size = size.min(50.0 * st.set.lyric_size);
        let f = |z: f32| style(Face::Stage, z).lead(1.0);
        let mut z = size.round();
        while z > 15.0 && ui.t.width(&x.text, f(z)) > ring * 4.0 { z -= 1.0; }
        let run = ui.t.shape(&x.text, f(z), None);
        let key = id("orb", j as u64 ^ st.now.unwrap_or(0) << 8);
        let an = ui.anim_from(key, 1.9, (j - ci) as f32 * 1.9, Spring { response: 0.62, damp: 0.92 });
        let al = (1.0 - (an.abs() - 0.15) / 0.9).clamp(0.0, 1.0);
        if al < 0.01 { continue; }
        let sway = if st.set.reduce_motion { 0.0 } else { (st.drift.get() * 0.35).sin() * 0.05 };
        let words = spans(x);
        let at: Vec<usize> = run.glyphs.iter().map(|g| g.at as usize).collect();
        ui.arc_text(&run, cx, cy, ring, an + sway, |n| {
            let done = words.iter().find(|w| at[n] >= w.0 && at[n] < w.1).map(|w| (((secs - w.2) / (w.3 - w.2).max(0.08)) as f32).clamp(0.0, 1.0)).unwrap_or(1.0);
            (a(s.ink, al * (0.40 + 0.60 * done)), 0.0)
        });
    }
    if let Some(i) = i { let x = &l.lines[i]; sub(ui, st, x, cx, r.b() - 58.0, r.w * 0.8, 1.0); upcoming(ui, l, i, cx, r.b() - 28.0, r.w * 0.8); }
}

/// The visualizer has the room; the words stay low and calm.
fn subtitle(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    scope::draw(ui, st, st.set.vis.min(scope::MODES.len() - 1), r.pad(0.0, 0.0, 0.0, 128.0), 1.0);
    let v = rect(r.x, r.b() - 116.0, r.w, 110.0);
    let i = l.at(secs + 0.1);
    if waiting(ui, st, l, i, v, secs) { return; }
    let x = &l.lines[i.unwrap()];
    let (run, size) = fitted(ui, &x.text, Face::Title, 38.0 * st.set.lyric_size, r.w * 0.8, 2, 1.25);
    let run = centred(&run);
    let e = ui.anim_from(id("su", i.unwrap() as u64 ^ st.now.unwrap_or(0)), 0.0, 1.0, SNAP).clamp(0.0, 1.0);
    let y = v.y + if x.sub.is_some() && st.set.translate { 4.0 } else { (v.h - run.h) / 2.0 };
    sung(ui, x, &run, r.cx() - run.w / 2.0, y, 1.0, secs, e, a(s.ink, e), a(s.ink, 0.42 * e));
    if st.set.ruby { ruby(ui, x, &run, r.cx() - run.w / 2.0, y, 1.0, size, a(s.ink2, e)); }
    sub(ui, st, x, r.cx(), y + run.h + 4.0, r.w * 0.9, e);
}
