//! Twelve ways to show the words. All of them read the same timed lines; none draws anything behind the type,
//! so letters stay clean on any artwork.
use super::*;
use ao_library::lyrics::{Line, Lyrics};
use crate::gfx::text::{scripts::{tall, unspaced}, Shaped};
use unicode_segmentation::UnicodeSegmentation;
use std::rc::Rc;

pub const STYLES: [(&str, &str); 12] = [("Surge", "Each word lands as it is sung"), ("Cascade", "Lines ripple past, one by one"), ("Spectrum", "Letters rise with the sound beneath them"), ("Waveform", "Words float on a slow wave"), ("Orbit", "Lines circle the sleeve"), ("Subtitle", "Quiet words under your visualizer"),
    ("Glow", "Light sweeps through each line as it is sung"), ("Neon", "Every word flickers on like a sign"), ("Poster", "Words packed edge to edge"), ("Focus", "Words come out of a blur"), ("Typewriter", "Typed out in time"), ("Karaoke", "Two lines and a bouncing ball")];
/// The order they are offered in. The numbers saved in settings never change.
pub const ORDER: [usize; 12] = [6, 0, 1, 9, 7, 8, 2, 3, 4, 10, 11, 5];

pub fn draw(ui: &mut Ui, st: &mut State, style_no: usize, l: &Lyrics, r: Rect, secs: f64) {
    if !l.synced { cascade(ui, st, l, r.pad(r.w * 0.18, 0.0, r.w * 0.18, 0.0), secs, 34.0, false); return; }
    let k = st.set.lyric_size;
    match style_no {
        0 => surge(ui, st, l, r, secs), 2 => spectrum(ui, st, l, r, secs), 3 => waveform(ui, st, l, r, secs), 4 => orbit(ui, st, l, r, secs), 5 => subtitle(ui, st, l, r, secs),
        6 => cascade(ui, st, l, r.pad(r.w * 0.10, 0.0, r.w * 0.08, 0.0), secs, (r.h * 0.092).clamp(36.0, 92.0) * k, true),
        7 => neon(ui, st, l, r, secs), 8 => poster(ui, st, l, r, secs), 9 => focus(ui, st, l, r, secs), 10 => typewriter(ui, st, l, r, secs), 11 => karaoke(ui, st, l, r, secs),
        _ => cascade(ui, st, l, r.pad(r.w * 0.14, 0.0, r.w * 0.10, 0.0), secs, (r.h * 0.075).clamp(32.0, 74.0) * k, false),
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
/// Words, or single characters where a script does not put spaces between words.
fn toks(x: &Line) -> Vec<Tok> {
    let sp = spans(x);
    let mut v: Vec<Tok> = vec![];
    for w in x.text.split_whitespace() {
        let at = w.as_ptr() as usize - x.text.as_ptr() as usize;
        if w.chars().any(unspaced) { for (i, c) in w.grapheme_indices(true) { v.push(Tok { text: c.to_string(), at: at + i, gap: false, t: 0.0 }); } if let Some(t) = v.last_mut() { t.gap = true; } }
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
        let (mut x0, mut x1, mut y, mut row) = (f32::MAX, 0.0f32, 0.0, 0);
        for g in run.glyphs.iter().filter(|g| (g.at as usize) >= *b0 && (g.at as usize) < *b1) { if x0 == f32::MAX { y = g.y; row = g.row; } if g.row == row { x0 = x0.min(g.x); x1 = x1.max(g.x + g.w); } }
        if x0 == f32::MAX { continue; }
        // Glyph y is the baseline; readings sit just above the tall characters.
        ui.text_c(px + (x0 + x1) * 0.5 * sc, py + (y - size * 1.24) * sc, t, style(Face::Medium, (size * 0.30).max(10.0)).lead(1.0), c);
    }
}
fn has_ruby(st: &State, l: &Lyrics) -> bool { st.set.ruby && l.lines.iter().any(|x| !x.ruby.is_empty()) }

/// A stretch of a shaped line that fills from one end to the other between two moments.
struct Part { t0: f64, t1: f64, x0: f32, x1: f32 }
/// How a line fills with light. Real word timings when the file has them; otherwise, if `guess`, an even sweep
/// at a singing pace across the time the line has.
struct Sweep { parts: Vec<Part>, of: Vec<Option<usize>>, rtl: bool }
impl Sweep {
    fn new(x: &Line, run: &Shaped, guess: bool) -> Sweep {
        let g = &run.glyphs;
        let grow = |p: &mut Part, a: f32, w: f32| { p.x0 = p.x0.min(a); p.x1 = p.x1.max(a + w); };
        let new = |t0, t1| Part { t0, t1, x0: f32::MAX, x1: 0.0 };
        let (mut parts, mut of): (Vec<Part>, Vec<Option<usize>>) = (vec![], vec![]);
        if !x.words.is_empty() {
            let sp = spans(x);
            parts = sp.iter().map(|s| new(s.2, s.3)).collect();
            of = g.iter().map(|g| sp.iter().position(|s| (g.at as usize) >= s.0 && (g.at as usize) < s.1)).collect();
        } else if guess {
            // One part for every row the line wraps into.
            let mut row = u16::MAX;
            for q in g { if q.row != row { row = q.row; parts.push(new(0.0, 0.0)); } of.push(Some(parts.len() - 1)); }
        }
        for (q, o) in g.iter().zip(&of) { if let Some(o) = o { grow(&mut parts[*o], q.gx, q.gw); } }
        if x.words.is_empty() && guess {
            let n = x.text.graphemes(true).count() as f64;
            let len = (n * 0.085).clamp(0.7, 6.0).min((x.end - x.at).max(0.4) * 0.88);
            let all: f32 = parts.iter().map(|p| p.x1 - p.x0).sum::<f32>().max(1.0);
            let mut t = x.at;
            for p in &mut parts { p.t0 = t; t += len * ((p.x1 - p.x0) / all) as f64; p.t1 = t; }
        }
        Sweep { parts, of, rtl: run.rtl }
    }
    /// Progress of the part a glyph belongs to: below 0 not begun, above 1 finished. None when it is not timed.
    fn f(&self, n: usize, secs: f64) -> Option<f32> { let p = &self.parts[(*self.of.get(n)?)?]; Some(((secs - p.t0) / (p.t1 - p.t0).max(0.05)) as f32) }
    /// Where the light has reached in that part, from the run's left edge.
    fn edge(&self, n: usize, secs: f64) -> Option<f32> { let f = self.f(n, secs)?; let p = &self.parts[self.of[n]?]; Some(if self.rtl { p.x1 - (p.x1 - p.x0) * f } else { p.x0 + (p.x1 - p.x0) * f }) }
    /// How lit one glyph is, 0..1.
    fn lit(&self, n: usize, g: &crate::gfx::text::Glyph, secs: f64) -> f32 { match self.edge(n, secs) { None => 1.0, Some(e) => { let d = if self.rtl { g.gx + g.gw - e } else { e - g.gx }; (d / g.gw.max(1.0)).clamp(0.0, 1.0) } } }
}

/// Fills word by word when the file carries word timings, and lights whole when it does not, unless told to `guess`.
fn sung(ui: &mut Ui, x: &Line, run: &Rc<Shaped>, px: f32, py: f32, sc: f32, secs: f64, on: f32, lit: [f32; 4], dim: [f32; 4], guess: bool, lift: f32) {
    if (x.words.is_empty() && !guess) || on < 0.02 { ui.run_with(run, px, py, sc, false, |_, _| Some((lit, None))); return; }
    let sw = Sweep::new(x, run, guess);
    let soft = if guess { 16.0 } else { 7.0 };
    ui.run_lift(run, px, py, sc, false, |n, _| {
        let (Some(f), Some(e)) = (sw.f(n, secs), sw.edge(n, secs)) else { return Some((lit, None, 0.0)) };
        let dy = -lift * (f.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).sin();
        let g = &run.glyphs[n];
        let far = if sw.rtl { g.gx - e } else { e - g.gx - g.gw } * sc;
        Some(if f <= 0.0 { (dim, None, 0.0) } else if far > soft { (lit, None, dy) }
            // Reading right to left, the lit side is the right one.
            else if sw.rtl { (lit, Some((dim, px + e * sc, soft)), dy) } else { (dim, Some((lit, px + e * sc, soft)), dy) })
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
pub fn cascade(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64, size: f32, glow: bool) {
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
    let guess = glow;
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
        let right = if two { side(l, x) } else { run.rtl as u8 as f32 };
        let px = r.x + right * (r.w - run.w);
        if x.text.is_empty() { if cur == Some(i) && x.end - x.at > 3.0 { dots(ui, st, r.x + 8.0, y + size * 0.4, x, secs, on); } continue; }
        let b = rect(px - 14.0, y - 8.0, run.w.max(120.0) + 28.0, hs[i] + 14.0);
        let q = ui.button(k ^ 2, b);
        let h = ui.on(k ^ 3, q.hover);
        ui.fill(b, 14.0, a(s.ink, 0.06 * h));
        if q.clicked { st.engine.seek(x.at); st.hand.0 = 0.0; }
        let dim = if browsing { 0.62 } else { (0.44 - 0.055 * far.abs()).max(0.10) };
        let al = dim + (1.0 - dim) * on + 0.2 * h * (1.0 - on);
        let sc = 0.955 + 0.045 * on;
        let px = px + right * run.w * (1.0 - sc);
        if glow {
            // Lines away from the voice fall out of focus; under a moving hand they stay readable.
            let b = ui.anim(k ^ 4, if browsing || h > 0.3 { 0.0 } else { (far.abs() * 0.34).min(0.92) }, GLIDE).clamp(0.0, 1.0) * (1.0 - on);
            if b > 0.02 { ui.halo(&run, px, y, sc, 5.0, 0.0, |_, _| (a(s.ink, al * b * 1.15), 0.0, 1.0)); }
            if on > 0.02 {
                let sw = Sweep::new(x, &run, true);
                let c = mix(s.ink, pal(st, 0), 0.35);
                let k = if st.set.reduce_motion { 0.0 } else { st.listen.kick };
                ui.halo(&run, px, y, sc, 20.0, 0.75, |n, gx| {
                    let Some(e) = sw.edge(n, secs) else { return (a(c, 0.0), 0.0, 1.0) };
                    let f = sw.f(n, secs).unwrap_or(0.0);
                    // Brightest at the light's front, easing off behind it.
                    let d = if sw.rtl { gx - e } else { e - gx } / size;
                    let v = if d < 0.0 { (1.0 + d * 1.6).max(0.0) } else { (1.0 - d * 0.16).max(0.22) };
                    let v = v * (f * 8.0).clamp(0.0, 1.0) * (1.0 - (f - 1.0).max(0.0) * 0.5).max(0.25);
                    (a(c, on * v * (0.62 + 0.3 * k)), 0.0, 1.0)
                });
            }
            let al = al * (1.0 - b);
            sung(ui, x, &run, px, y, sc, secs, on, a(s.ink, al), a(s.ink, 0.30f32.min(al)), guess, if st.set.reduce_motion { 0.0 } else { size * 0.035 * on });
        } else { sung(ui, x, &run, px, y, sc, secs, on, a(s.ink, al), a(s.ink, dim.max(0.34)), guess, 0.0); }
        if rb { ruby(ui, x, &run, px, y, sc, size, a(s.ink2, al)); }
        if let (Some(t), true) = (&x.sub, show_sub) { let z = ui.t.shape(t, tr, Some(w)); let zx = r.x + right * (r.w - z.w); ui.run_with(&z, zx, y + run.h * sc + 4.0, sc, false, |_, _| Some((a(s.ink2, al * 0.8), None))); }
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
        let ltr = !ui.t.shape(&x.text, style(Face::Condensed, 34.0), None).rtl;
        let rb = st.set.ruby && !x.ruby.is_empty();
        let lead = if tall(&x.text) { 1.24 } else { 0.92 };
        let mut size = (168.0f32 * st.set.lyric_size).min(r.h * 0.42);
        let (rowsv, face) = loop {
            let f = style(Face::Condensed, size).lead(0.92);
            let sp = size * 0.20;
            let (mut rows, mut cur, mut cw): (Vec<(Vec<(usize, f32)>, f32)>, Vec<(usize, f32)>, f32) = (vec![], vec![], 0.0);
            let mut over = false;
            for (k, w) in words.iter().enumerate() { let ww = ui.t.width(&w.text, f); over |= ww > r.w; if cw + ww > r.w && !cur.is_empty() { rows.push((std::mem::take(&mut cur), cw - sp)); cw = 0.0; } cur.push((k, cw)); cw += ww + if w.gap { sp } else { 0.0 }; }
            rows.push((cur, cw - sp));
            if ltr { } else { for (row, w) in &mut rows { for (k, wx) in row { *wx = *w - *wx - ui.t.width(&words[*k].text, f); } } }
            if (!over && rows.len() as f32 * size * lead <= r.h * 0.74 && rows.len() <= 4) || size <= 34.0 { break (rows, f); }
            size = (size * 0.92).round();
        };
        let lh = size * if rb { 1.28 } else { lead };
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
    loop { let z = ui.t.shape(t, style(f, size).lead(lead), Some(w)); let long = t.split_whitespace().filter(|v| !v.chars().any(unspaced)).map(|v| ui.t.width(v, style(f, size))).fold(0.0, f32::max); if (z.lines <= rows && long <= w) || size <= 22.0 { return (z, size); } size = (size * 0.93).floor(); }
}
/// x offset that centres each wrapped line of a run.
fn centring(run: &Shaped) -> Vec<f32> {
    let mut w = vec![0f32; run.lines.max(1)];
    for g in &run.glyphs { let r = &mut w[g.row as usize]; *r = r.max(g.gx + g.gw); }
    run.glyphs.iter().map(|g| (run.w - w[g.row as usize]) / 2.0).collect()
}
fn centred(run: &Rc<Shaped>) -> Rc<Shaped> { let o = centring(run); Rc::new(Shaped { glyphs: run.glyphs.iter().zip(o).map(|(g, d)| { let mut g = *g; g.x += d; g.gx += d; g }).collect(), w: run.w, h: run.h, lines: run.lines, rtl: run.rtl }) }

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
    let sw = Sweep::new(x, &run, false);
    ui.run_free(&run, px, py, |n, gx| {
        let f = (gx / run.w.max(1.0)).clamp(0.0, 1.0);
        let b = 10.0 + f * 190.0;
        let v = (sp[b as usize] * (1.0 - b.fract()) + sp[b as usize + 1] * b.fract()) * if still { 0.0 } else { 1.0 };
        let v = v * v;
        let hue = mix(mix(warm[0], warm[1], (f * 2.0).min(1.0)), warm[2], (f * 2.0 - 1.0).max(0.0));
        let done = sw.lit(n, &run.glyphs[n], secs);
        let c = mix(s.ink, hue, (v * 1.4).min(0.85));
        (a(c, e * (0.36 + 0.64 * done)), -v * size * 0.34 + 16.0 * (1.0 - e), 1.0 + v * 0.10)
    });
    if st.set.ruby { ruby(ui, x, &run, px, py, 1.0, size, a(s.ink2, e)); }
    sub(ui, st, x, r.cx(), py + run.h + 18.0, r.w * 0.9, e);
    upcoming(ui, l, i, r.cx(), r.b() - 34.0, r.w * 0.8);
}

/// The line floats on a slow swell. The swell follows how loud each range is, never the raw signal, so the words
/// glide; the live waveform plays out as fine detail on the stroke below them.
fn waveform(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let n = 160usize;
    let calm = Spring { response: 0.95, damp: 1.0 };
    let on = if st.set.reduce_motion || !st.playing() { 0.0 } else { 1.0 };
    let (lo, mid) = (ui.anim(id("wv-lo", 0), on * (0.35 + 0.65 * st.listen.bass.min(1.0)), calm), ui.anim(id("wv-mid", 0), on * (0.25 + 0.75 * st.listen.mid.min(1.0)), calm));
    let (t, tau) = (st.drift.get(), std::f32::consts::TAU);
    let swell = |f: f32| r.h * (0.052 * lo * (tau * (f * 0.9 - t * 0.11)).sin() + 0.020 * mid * (tau * (f * 2.1 + t * 0.07)).sin());
    let live: Vec<f32> = {
        let tr = &st.listen.trace;
        let half = tr.len() / 2;
        let mut p: Vec<f32> = (0..=n).map(|k| { let c = k * (half - 33) / n; (c..c + 32).map(|q| tr[q * 2] + tr[q * 2 + 1]).sum::<f32>() / 64.0 }).collect();
        for _ in 0..2 { let q = p.clone(); for k in 0..=n { let (a, b) = (k.saturating_sub(2), (k + 2).min(n)); p[k] = q[a..=b].iter().sum::<f32>() / (b - a + 1) as f32; } }
        p.iter().enumerate().map(|(k, v)| ui.anim(id("wv", k as u64), on * (v * 60.0).clamp(-15.0, 15.0), Spring { response: 0.16, damp: 1.0 })).collect()
    };
    let base = r.cy() + 34.0;
    let (c0, c1) = (pal(st, 0), pal(st, 1));
    for k in 0..n { let (f, g) = (k as f32 / n as f32, (k + 1) as f32 / n as f32); let fade = |f: f32| (f * 6.0).min((1.0 - f) * 6.0).min(1.0); ui.line((r.x + r.w * f, base + swell(f) + live[k]), (r.x + r.w * g, base + swell(g) + live[k + 1]), 3.0, a(mix(c0, c1, f), 0.9 * fade(f)), a(mix(c0, c1, g), 0.9 * fade(g)), 0.0, 0.0); }
    let i = l.at(secs + 0.1);
    if waiting(ui, st, l, i, rect(r.x, r.y - 90.0, r.w, r.h), secs) { return; }
    let i = i.unwrap();
    let x = &l.lines[i];
    let (run, size) = fitted(ui, &x.text, Face::Stage, 88.0 * st.set.lyric_size, r.w * 0.88, 2, 1.2);
    let run = centred(&run);
    let e = ui.anim_from(id("wv-in", i as u64 ^ st.now.unwrap_or(0)), 0.0, 1.0, SNAP).clamp(0.0, 1.0);
    let (px, py) = (r.cx() - run.w / 2.0, base - 34.0 - run.h);
    let sw = Sweep::new(x, &run, false);
    ui.run_free(&run, px, py, |n, gx| {
        let done = sw.lit(n, &run.glyphs[n], secs);
        (a(s.ink, e * (0.36 + 0.64 * done)), swell((px + gx - r.x) / r.w) + 14.0 * (1.0 - e), 1.0)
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
        let sw = Sweep::new(x, &run, false);
        ui.arc_text(&run, cx, cy, ring, an + sway, |n| {
            let done = sw.lit(n, &run.glyphs[n], secs);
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
    sung(ui, x, &run, r.cx() - run.w / 2.0, y, 1.0, secs, e, a(s.ink, e), a(s.ink, 0.42 * e), false, 0.0);
    if st.set.ruby { ruby(ui, x, &run, r.cx() - run.w / 2.0, y, 1.0, size, a(s.ink2, e)); }
    sub(ui, st, x, r.cx(), y + run.h + 4.0, r.w * 0.9, e);
}

/// A centred line of glowing tubes. Each word strikes, stutters and holds.
fn neon(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let i = l.at(secs + 0.1);
    if waiting(ui, st, l, i, r, secs) { return; }
    let i = i.unwrap();
    let x = &l.lines[i];
    let (run, size) = fitted(ui, &x.text, Face::Title, 108.0 * st.set.lyric_size, r.w * 0.90, 3, 1.22);
    let run = centred(&run);
    let e = ui.anim_from(id("ne-in", i as u64 ^ st.now.unwrap_or(0)), 0.0, 1.0, SNAP).clamp(0.0, 1.0);
    let (px, py) = (r.cx() - run.w / 2.0, r.cy() - run.h / 2.0);
    let sw = Sweep::new(x, &run, true);
    let still = st.set.reduce_motion;
    let kick = if still { 0.0 } else { st.listen.kick };
    let (c0, c1) = (pal(st, 0), pal(st, 1));
    // Words light one after another, so each keeps the moment its first letter was reached.
    let word: Vec<usize> = { let mut w = vec![0; run.glyphs.len()]; for (n, g) in run.glyphs.iter().enumerate() { w[n] = x.text[..(g.at as usize).min(x.text.len())].rfind(char::is_whitespace).map_or(0, |p| p + 1); } w };
    let start = |n: usize| -> f64 { let (mut a, mut t) = (f32::MAX, x.at); for (m, g) in run.glyphs.iter().enumerate() { if word[m] == word[n] { if let Some(p) = sw.of.get(m).copied().flatten() { let p = &sw.parts[p]; let k = if sw.rtl { p.x1 - g.gx - g.gw } else { g.gx - p.x0 } / (p.x1 - p.x0).max(1.0); if k < a { a = k; t = p.t0 + (p.t1 - p.t0) * k.max(0.0) as f64; } } } } t };
    let on: Vec<f32> = (0..run.glyphs.len()).map(|n| {
        let t = (secs - start(n)) as f32;
        if t < 0.0 { return 0.0; }
        if still || t > 0.34 { return 1.0; }
        // Dark, bright, dark again, then steady: the same stutter every time for a given word.
        let q = (t / 0.045) as u64;
        if ao_library::hash(&format!("{}{q}", word[n])) % 5 < 2 { 0.25 } else { 0.55 + 0.45 * t / 0.34 }
    }).collect();
    let tint = |gx: f32| mix(c0, c1, (gx / run.w.max(1.0)).clamp(0.0, 1.0));
    ui.halo(&run, px, py, 1.0, 46.0, 0.7, |n, gx| (a(tint(gx), e * on[n] * (0.55 + 0.35 * kick)), 0.0, 1.0));
    ui.halo(&run, px, py, 1.0, 12.0, 0.7, |n, gx| (a(tint(gx), e * on[n] * 0.85), 0.0, 1.0));
    ui.run_free(&run, px, py, |n, gx| (mix(a(tint(gx), 0.22 * e), a(mix(tint(gx), [1.0, 0.99, 0.97, 1.0], 0.80), e), on[n]), 0.0, 1.0));
    if st.set.ruby { ruby(ui, x, &run, px, py, 1.0, size, a(s.ink2, e)); }
    sub(ui, st, x, r.cx(), py + run.h + 22.0, r.w * 0.9, e);
    upcoming(ui, l, i, r.cx(), r.b() - 34.0, r.w * 0.8);
}

/// Every row runs the full width, so short words stand taller than long ones.
fn poster(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let now = secs + 0.10;
    let i = l.at(now);
    if waiting(ui, st, l, i, r, secs) { return; }
    let i = i.unwrap();
    let x = &l.lines[i];
    let words = toks(x);
    if words.is_empty() { return; }
    let rtl = ui.t.shape(&x.text, style(Face::Condensed, 34.0), None).rtl;
    let area = rect(r.x + r.w * 0.05, r.y + 8.0, r.w * 0.90, r.h - 92.0);
    let lead = if tall(&x.text) { 1.22 } else { 0.86 };
    let unit = style(Face::Condensed, 100.0);
    let ws: Vec<f32> = words.iter().map(|w| ui.t.width(&w.text, unit) + if w.gap { 20.0 } else { 0.0 }).collect();
    let total: f32 = ws.iter().sum();
    // Rows of about equal weight; the count that fills the space best wins.
    let mut best: (f32, Vec<(usize, usize, f32)>) = (0.0, vec![]);
    for n in 1..=words.len().min(5) {
        let (mut rows, mut from, mut w) = (vec![], 0, 0.0f32);
        for k in 0..words.len() { w += ws[k]; let left = words.len() - k - 1; if (w >= total / n as f32 * 0.86 && rows.len() + 1 < n) || left + rows.len() + 1 < n || left == 0 { rows.push((from, k + 1, w - if words[k].gap { 20.0 } else { 0.0 })); from = k + 1; w = 0.0; } }
        let sized: Vec<(usize, usize, f32)> = rows.iter().map(|q| (q.0, q.1, (area.w / q.2.max(1.0) * 100.0).min(230.0 * st.set.lyric_size.max(0.8)))).collect();
        let h: f32 = sized.iter().map(|q| q.2 * lead).sum();
        let k = (area.h / h).min(1.0);
        let fill: f32 = sized.iter().zip(&rows).map(|(q, o)| q.2 * k * o.2 * q.2 * k / 100.0).sum();
        if fill > best.0 { best = (fill, sized.iter().map(|q| (q.0, q.1, (q.2 * k).floor().max(18.0))).collect()); }
    }
    let rows = best.1;
    let high: f32 = rows.iter().map(|q| q.2 * lead).sum();
    let mut y = area.cy() - high / 2.0;
    for (ri, (a0, b0, size)) in rows.iter().enumerate() {
        let f = style(Face::Condensed, *size).lead(1.0);
        let runs: Vec<_> = words[*a0..*b0].iter().map(|w| ui.t.shape(&w.text, f, None)).collect();
        let w: f32 = runs.iter().zip(&words[*a0..*b0]).map(|(z, t)| z.w + if t.gap { size * 0.20 } else { 0.0 }).sum::<f32>() - if words[*b0 - 1].gap { size * 0.20 } else { 0.0 };
        let mut wx = 0.0;
        for (z, t) in runs.iter().zip(&words[*a0..*b0]) {
            let key = id("po", (i as u64) << 16 ^ t.at as u64 ^ st.now.unwrap_or(0));
            let e = ui.anim_from(key, 0.0, (now >= t.t) as u8 as f32, NAV).clamp(0.0, 1.05);
            let px = r.cx() - w / 2.0 + if rtl { w - wx - z.w } else { wx };
            // Waiting words are already set in the page, barely there; singing inks them in.
            let heat = (1.0 - ((secs - t.t) as f32 / 0.9)).clamp(0.0, 1.0);
            let c = mix(s.ink, pal(st, ri % 3), 0.18 + heat * 0.72);
            let k = 1.0 + if st.set.reduce_motion { 0.0 } else { 0.015 * st.listen.kick * e };
            let py = y - size * if lead > 1.0 { -0.06 } else { 0.07 } + size * 0.10 * (1.0 - e);
            ui.run_with(z, px - z.w * (k - 1.0) / 2.0, py, k, false, |_, _| Some((a(c, 0.10 + 0.90 * e.min(1.0)), None)));
            wx += z.w + if t.gap { size * 0.20 } else { 0.0 };
        }
        y += size * lead;
    }
    sub(ui, st, x, r.cx(), r.b() - 74.0, r.w * 0.9, 1.0);
    upcoming(ui, l, i, r.cx(), r.b() - 34.0, r.w * 0.8);
}

/// Each word begins as a patch of light and sharpens as it is sung.
fn focus(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let now = secs + 0.16;
    let i = l.at(now);
    if waiting(ui, st, l, i, r, secs) { return; }
    let i = i.unwrap();
    for back in [1usize, 0] {
        let Some(j) = i.checked_sub(back) else { continue };
        let x = &l.lines[j];
        if x.text.is_empty() { continue; }
        // The old line melts back into light while the new one forms.
        let gone = if back == 1 { ((now - l.lines[i].at) / 0.45).clamp(0.0, 1.0) as f32 } else { 0.0 };
        if gone >= 1.0 { continue; }
        let (run, size) = fitted(ui, &x.text, Face::Stage, 100.0 * st.set.lyric_size, r.w * 0.88, 3, 1.22);
        let run = centred(&run);
        let (px, py) = (r.cx() - run.w / 2.0, r.cy() - run.h / 2.0 - 26.0 * gone);
        let sw = Sweep::new(x, &run, true);
        let c = mix(s.ink, pal(st, 0), 0.30);
        let at = |n: usize| -> f32 {
            let g = &run.glyphs[n];
            let Some(p) = sw.of.get(n).copied().flatten().map(|p| &sw.parts[p]) else { return 1.0 };
            let k = if sw.rtl { p.x1 - g.gx - g.gw } else { g.gx - p.x0 } / (p.x1 - p.x0).max(1.0);
            let t = ((now - p.t0 - (p.t1 - p.t0) * k.max(0.0) as f64) / 0.42).clamp(0.0, 1.0) as f32;
            t * t * (3.0 - 2.0 * t)
        };
        ui.halo(&run, px, py, 1.0, 15.0, 0.25, |n, _| { let e = at(n); let v = (0.16 + 1.9 * e * (1.0 - e)).min(0.75).max(gone * 0.7) * (1.0 - gone); (a(c, v), size * 0.05 * (1.0 - e), 1.0 + 0.06 * (1.0 - e) + 0.05 * gone) });
        ui.run_free(&run, px, py, |n, _| { let e = at(n); (a(s.ink, e * e * (1.0 - gone * 1.8).max(0.0)), size * 0.05 * (1.0 - e), 1.0 + 0.06 * (1.0 - e) + 0.05 * gone) });
        if back == 0 { if st.set.ruby { ruby(ui, x, &run, px, py, 1.0, size, s.ink2); } sub(ui, st, x, r.cx(), py + run.h + 18.0, r.w * 0.9, 1.0); }
    }
    upcoming(ui, l, i, r.cx(), r.b() - 34.0, r.w * 0.8);
}

/// A page in the machine: the line types itself, and finished ones move up the paper.
fn typewriter(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let i = l.at(secs + 0.05);
    let Some(i) = i else { waiting(ui, st, l, None, r, secs); return };
    let size = (42.0 * st.set.lyric_size).min(r.w * 0.045).round();
    let f = style(Face::Mono, size).lead(1.45);
    let area = r.pad(r.w * 0.13, 0.0, r.w * 0.13, 0.0);
    let line = r.cy() + size * 0.4;
    ui.push_clip(r.pad(0.0, 0.0, 0.0, 30.0), 70.0);
    let mut y = line;
    for j in (i.saturating_sub(7)..=i).rev() {
        let x = &l.lines[j];
        if x.text.is_empty() { if j == i && x.end - x.at > 3.0 { dots(ui, st, area.x + 8.0, line + size * 0.6, x, secs, 1.0); } if j != i { y -= size * 0.9; } continue; }
        let run = ui.t.shape(&x.text, f, Some(area.w));
        if j != i { y -= run.h; }
        let py = ui.anim_from(id("ty", j as u64 ^ st.now.unwrap_or(0) << 9), line, y, SNAP);
        if py + run.h < r.y - 60.0 { break; }
        let px = if run.rtl { area.r() - run.w } else { area.x };
        if j != i { let al = (0.44 - 0.07 * (i - j) as f32).max(0.08); ui.run(&run, px, py, a(s.ink, al), 1.0); continue; }
        let sw = Sweep::new(x, &run, true);
        let mut head: Option<(f32, f32, u16)> = None;
        // A key lands whole: letters are either on the paper or not.
        let down: Vec<bool> = run.glyphs.iter().enumerate().map(|(n, g)| sw.lit(n, g, secs + 0.05) > 0.35).collect();
        for (g, d) in run.glyphs.iter().zip(&down) { if *d { let hx = if sw.rtl { g.gx } else { g.gx + g.gw }; head = Some(match head { Some((ox, oy, r)) if r == g.row => (if sw.rtl { ox.min(hx) } else { ox.max(hx) }, oy, r), _ => (hx, g.y, g.row) }); } }
        ui.run_with(&run, px, py, 1.0, true, |n, _| down[n].then_some((s.ink, None)));
        let (hx, hy, _) = head.unwrap_or((if sw.rtl { run.w } else { 0.0 }, run.glyphs.first().map_or(size, |g| g.y), 0));
        let busy = down.iter().any(|d| !d);
        if busy || (ui.time * 1.8).fract() < 0.55 { let w = size * 0.52; ui.fill(rect(px + if sw.rtl { hx - w - 4.0 } else { hx + 4.0 }, py + hy - size * 0.78, w, size * 0.98), 2.0, a(s.accent, 0.92)); }
        sub(ui, st, x, r.cx(), py + run.h + 16.0, area.w, 1.0);
    }
    ui.pop_clip();
    ui.moving = true;
}

/// The bar on a Saturday night: two lines, colour running through them, a ball to follow.
fn karaoke(ui: &mut Ui, st: &mut State, l: &Lyrics, r: Rect, secs: f64) {
    let s = ui.skin;
    let list: Vec<usize> = (0..l.lines.len()).filter(|i| !l.lines[*i].text.is_empty()).collect();
    let i = l.at(secs);
    if waiting(ui, st, l, i, r, secs) { return; }
    let i = i.unwrap();
    let at = list.iter().position(|k| *k == i).unwrap_or(0);
    let max = 76.0 * st.set.lyric_size;
    let (c0, c1) = (pal(st, 0), pal(st, 1));
    for row in 0..2usize {
        // The rows take turns: while one is sung the other already shows what comes next.
        let k = if at % 2 == row { at } else { at + 1 };
        let Some(j) = list.get(k).copied() else { continue };
        let x = &l.lines[j];
        let (run, size) = fitted(ui, &x.text, Face::Stage, max, r.w * 0.86, 1, 1.2);
        let e = ui.anim_from(id("ka", j as u64 ^ st.now.unwrap_or(0)), 0.0, 1.0, GLIDE).clamp(0.0, 1.0);
        let left = (row == 0) != run.rtl;
        let px = if left { r.x + r.w * 0.05 } else { r.r() - r.w * 0.05 - run.w };
        let py = r.cy() + if row == 0 { -max * 1.55 } else { max * 0.45 } + (max - size) * 0.6 + 12.0 * (1.0 - e);
        let live = j == i;
        let on = ui.anim(id("ka-on", j as u64), live as u8 as f32, SNAP).clamp(0.0, 1.0);
        let col = mix(c0, c1, 0.25);
        if live {
            let sw = Sweep::new(x, &run, true);
            ui.halo(&run, px, py, 1.0, 18.0, 0.6, |n, _| (a(col, 0.55 * e * sw.lit(n, &run.glyphs[n], secs)), 0.0, 1.0));
            sung(ui, x, &run, px, py, 1.0, secs, 1.0, a(mix(col, [1.0; 4], 0.15), e), a(s.ink, 0.86 * e), true, 0.0);
            // One hop per word, landing on its middle as it begins.
            let mut hops: Vec<(f64, f32)> = vec![];
            let mut was = usize::MAX;
            for (n, g) in run.glyphs.iter().enumerate() {
                let w = x.text[..(g.at as usize).min(x.text.len())].rfind(char::is_whitespace).map_or(0, |p| p + 1);
                let Some(p) = sw.of.get(n).copied().flatten().map(|p| &sw.parts[p]) else { continue };
                if w == was { continue; }
                was = w;
                let (mut a0, mut a1) = (f32::MAX, 0f32);
                for q in run.glyphs.iter().filter(|q| x.text[..(q.at as usize).min(x.text.len())].rfind(char::is_whitespace).map_or(0, |p| p + 1) == w) { a0 = a0.min(q.gx); a1 = a1.max(q.gx + q.gw); }
                let k = if sw.rtl { p.x1 - a1 } else { a0 - p.x0 } / (p.x1 - p.x0).max(1.0);
                hops.push((p.t0 + (p.t1 - p.t0) * k.max(0.0) as f64, (a0 + a1) / 2.0));
            }
            hops.sort_by(|a, b| a.0.total_cmp(&b.0));
            if let Some(first) = hops.first().copied() {
                let n = hops.partition_point(|h| h.0 <= secs);
                let (from, to) = if n == 0 { ((x.at - 0.4, first.1 - 60.0), first) } else if n < hops.len() { (hops[n - 1], hops[n]) } else { (hops[n - 1], (hops[n - 1].0 + 0.5, hops[n - 1].1)) };
                let f = ((secs - from.0) / (to.0 - from.0).max(0.08)).clamp(0.0, 1.0) as f32;
                let up = if st.set.reduce_motion || n >= hops.len() { 0.0 } else { 4.0 * f * (1.0 - f) * size * 0.42 };
                let (bx, by) = (px + from.1 + (to.1 - from.1) * f, py + size * 0.02 - 14.0 - up);
                let b = rect(bx - 8.0, by - 8.0, 16.0, 16.0);
                ui.glow(b, 8.0, 14.0, a(col, 0.6 * on)); ui.fill(b, 8.0, a(s.ink, on));
            }
        } else { ui.run(&run, px, py, a(s.ink, 0.42 * e), 1.0); }
        if live { sub(ui, st, x, r.cx(), r.cy() + max * 1.9, r.w * 0.9, e); }
    }
}
