//! Settings, in tabs small enough to read without scrolling much.
use super::{browse::{begin, count, TOP}, shell::{WinCmd, LAYOUTS, SURFACES}, sound::wrap, *};
use crate::more::{Pick, ACTIONS, COUNTRIES};

pub const TABS: [&str; 7] = ["Look", "Reactivity", "Library", "Connections", "Keys", "Backup", "About"];
pub const SCENES: [&str; 10] = ["Smoke", "Liquid sleeve", "Kaleidoscope", "Silk", "Aurora", "Tide", "Lava", "Dusk", "Prism", "Still"];

pub fn page(ui: &mut Ui, st: &mut State, r: Rect, dy: f32, cmd: &mut Vec<WinCmd>) {
    let hk = id("set-h", st.more.set_tab as u64);
    let content = ui.scroll_end(hk).max(600.0);
    let o = begin(ui, st, r, content);
    let mut y = TOP + dy - o;

    ui.text(r.x - 3.0, y, "SETTINGS", DISPLAY, ui.head);
    let (hit, _) = ui.segments(id("set-tab", 0), r.x, y + 106.0, &TABS, st.more.set_tab.min(6));
    if let Some(i) = hit { st.more.set_tab = i; st.more.catch_key = None; let k = id("page-scroll", st.view_n); ui.scroll_to(k, 0.0); }
    y += 166.0;
    y += match st.more.set_tab { 0 => look(ui, st, r, y), 1 => react(ui, st, r, y), 2 => library(ui, st, r, y, cmd), 3 => connect(ui, st, r, y, cmd), 4 => keys(ui, st, r, y), 5 => backup(ui, r, y, cmd), _ => about(ui, st, r, y, cmd) };
    ui.scroll(hk, rect(0.0, 0.0, 0.0, 0.0), y + o - dy + ui.foot);
    ui.pop_clip();
}

pub fn panel(ui: &mut Ui, c: Rect) { let i = ui.skin.ink; ui.card(c, 18.0, a(i, 0.04), 0.0); }
/// Title, explanation and a switch. Returns (pressed, height).
pub fn switch(ui: &mut Ui, k: &str, c: Rect, title: &str, why: &str, on: bool) -> (bool, f32) {
    let s = ui.skin;
    ui.text_in(c.x, c.y, c.w - 70.0, title, HEAD, s.ink);
    let h = wrap(ui, c.x, c.y + 22.0, c.w - 80.0, why, BODY, s.ink2);
    (ui.toggle(id(k, 0), c.r() - 42.0, c.y + 4.0, on), h + 42.0)
}
/// Title, value and a slider on 0..1.
pub fn dial(ui: &mut Ui, k: &str, c: Rect, title: &str, shown: &str, v: f32) -> Option<f32> {
    let s = ui.skin;
    ui.text(c.x, c.y, title, HEAD, s.ink);
    ui.text_r(c.r(), c.y + 1.0, shown, MONO, s.ink2);
    ui.slider(id(k, 1), rect(c.x, c.y + 24.0, c.w, 16.0), v)
}
/// Chips that wrap onto as many rows as they need.
pub fn chips(ui: &mut Ui, k: &str, r: Rect, items: &[&str], sel: usize) -> (Option<usize>, f32) {
    let (mut x, mut y, mut hit) = (r.x, r.y, None);
    for (i, l) in items.iter().enumerate() { let w = ui.t.width(l, style(Face::Medium, 12.0)) + 24.0; if x + w > r.r() + 1.0 { x = r.x; y += 36.0; } if ui.chip(id(k, i as u64), x, y, l, i == sel).0 { hit = Some(i); } x += w + 7.0; }
    (hit, y - r.y + 36.0)
}

fn chips_h(ui: &mut Ui, w: f32, items: &[&str]) -> f32 { let (mut x, mut n) = (0.0, 1.0); for l in items { let cw = ui.t.width(l, style(Face::Medium, 12.0)) + 24.0; if x + cw > w + 1.0 { x = 0.0; n += 1.0; } x += cw + 7.0; } n * 36.0 }

fn look(ui: &mut Ui, st: &mut State, r: Rect, y0: f32) -> f32 {
    let s = ui.skin;
    let mut y = y0;
    ui.text(r.x, y, "Layout", TITLE, s.ink);
    y += 40.0;
    let gap = 14.0;
    let w = (r.w - gap * 4.0) / 5.0;
    for (i, (name, why)) in LAYOUTS.iter().enumerate() {
        let b = rect(r.x + i as f32 * (w + gap), y, w, w * 0.62);
        let q = ui.button(id("lay", i as u64), rect(b.x, b.y, w, b.h + 66.0));
        let on = st.set.layout == i;
        let h = ui.on(id("layh", i as u64), q.hover);
        ui.fill(b, 12.0, a(s.ink, 0.05 + 0.03 * h)); ui.outline(b, 12.0, if on { s.accent } else { a(s.ink, 0.12 + 0.2 * h) }, if on { 2.0 } else { 1.0 });
        let (c, d) = (if on { s.accent } else { s.ink2 }, a(s.ink, 0.14));
        let u = b.w / 100.0;
        let bar = |ui: &mut Ui, x: f32, y: f32, w: f32, h: f32, c: [f32; 4]| ui.fill(rect(b.x + x * u, b.y + y * u, w * u, h * u), (w.min(h) * u * 0.45).min(4.0), c);
        match i {
            0 => { bar(ui, 6.0, 7.0, 7.0, 48.0, c); bar(ui, 20.0, 46.0, 72.0, 9.0, c); for k in 0..3 { bar(ui, 20.0 + k as f32 * 25.0, 10.0, 21.0, 21.0, d); } }
            1 => { bar(ui, 6.0, 6.0, 88.0, 7.0, c); bar(ui, 6.0, 47.0, 88.0, 9.0, c); for k in 0..3 { bar(ui, 9.0 + k as f32 * 29.0, 19.0, 23.0, 21.0, d); } }
            2 => { bar(ui, 10.0, 38.0, 80.0, 18.0, c); for k in 0..3 { bar(ui, 12.0 + k as f32 * 27.0, 9.0, 22.0, 22.0, d); } }
            3 => { bar(ui, 6.0, 7.0, 27.0, 48.0, c); bar(ui, 40.0, 7.0, 54.0, 6.0, c); for k in 0..2 { bar(ui, 41.0 + k as f32 * 28.0, 20.0, 24.0, 24.0, d); } }
            _ => { bar(ui, 32.0, 47.0, 36.0, 8.0, c); for k in 0..3 { bar(ui, 10.0 + k as f32 * 28.0, 9.0, 23.0, 23.0, d); } }
        }
        ui.text(b.x + 2.0, b.b() + 9.0, name, style(Face::Semi, 13.0), if on { s.ink } else { s.ink2 });
        let z = ui.t.shape(why, style(Face::Text, 11.5).lead(1.3), Some(w - 4.0)); ui.run(&z, b.x + 2.0, b.b() + 28.0, s.ink3, 1.0);
        if q.clicked && !on { st.set.layout = i; st.save_soon(); }
    }
    y += w * 0.62 + 84.0;
    // Skins
    ui.text(r.x, y, "Theme", TITLE, s.ink);
    y += 40.0;
    let n = if r.w > 980.0 { 7 } else { 5 };
    let w = (r.w - gap * (n - 1) as f32) / n as f32;
    for (i, (key, name)) in skin::SKINS.iter().enumerate() {
        let k = skin::load(key);
        let b = rect(r.x + (i % n) as f32 * (w + gap), y + (i / n) as f32 * 118.0, w, 80.0);
        let q = ui.button(id("skin", i as u64), rect(b.x, b.y, b.w, 106.0));
        let on = st.set.skin == *key;
        let h = ui.on(id("skinh", i as u64), q.hover);
        let c = rect(b.x, b.y - 3.0 * h, b.w, b.h);
        ui.fill(c, 14.0, k.bg);
        ui.outline(c, 14.0, if on { s.accent } else { a(s.ink, 0.16 + 0.2 * h) }, if on { 2.0 } else { 1.0 });
        ui.fill(rect(c.x + 12.0, c.y + 13.0, c.w * 0.5, 6.0), 3.0, k.ink); ui.fill(rect(c.x + 12.0, c.y + 24.0, c.w * 0.34, 5.0), 2.5, k.ink3);
        ui.fill(rect(c.x + 8.0, c.b() - 30.0, c.w - 16.0, 22.0), 9.0, k.raised); ui.fill(rect(c.x + 14.0, c.b() - 25.0, 12.0, 12.0), 6.0, k.accent);
        ui.text_in(b.x + 2.0, b.b() + 7.0, b.w, name, style(Face::Medium, 12.0), if on { s.ink } else { s.ink2 });
        if q.clicked { st.set.skin = key.to_string(); st.save_soon(); }
    }
    y += skin::SKINS.len().div_ceil(n) as f32 * 118.0 + 14.0;
    let (c, c2, used) = pair(r, y, 330.0, 342.0);
    panel(ui, c);
    let x = c.x + 22.0; let cw = c.w - 44.0;
    ui.text(x, c.y + 18.0, "Colour", TITLE, s.ink);
    ui.text(x, c.y + 58.0, "Accent", HEAD, s.ink);
    if let (Some(i), _) = ui.segments(id("acc", 0), x, c.y + 82.0, &["Theme", "From the cover", "My own"], st.set.accent_from.min(2) as usize) { st.set.accent_from = i as u8; st.save_soon(); }
    if st.set.accent_from == 2 {
        let (h, sat, l) = ao_library::art::hsl(st.set.accent);
        let hr = rect(x, c.y + 130.0, cw, 14.0);
        for i in 0..72 { let q = ao_library::art::from_hsl(i as f32 / 72.0, 0.8, 0.6); ui.fill(rect(hr.x + hr.w * i as f32 / 72.0, hr.y + 4.0, hr.w / 72.0 + 0.5, 6.0), 0.0, [q[0], q[1], q[2], 1.0]); }
        if let Some(v) = ui.slider(id("acc-h", 0), hr, h) { st.set.accent = ao_library::art::from_hsl(v.min(0.999), sat.max(0.15), l.clamp(0.3, 0.8)); st.save_soon(); }
        if let Some(v) = ui.slider(id("acc-s", 0), rect(x, c.y + 154.0, cw, 14.0), sat) { st.set.accent = ao_library::art::from_hsl(h, v.max(0.05), l.clamp(0.3, 0.8)); st.save_soon(); }
        ui.text(x, c.y + 172.0, "Hue, then strength. AO keeps it readable on every theme.", style(Face::Text, 11.5), s.ink3);
    } else { wrap(ui, x, c.y + 128.0, cw, if st.set.accent_from == 1 { "Buttons and highlights take the main colour of whatever is playing." } else { "Themes change the interface. The visualizers always keep the artwork’s own colours." }, BODY, s.ink3); }
    ui.text(x, c.y + 204.0, "Reading the cover", HEAD, s.ink);
    if let (Some(i), _) = ui.segments(id("cov", 0), x, c.y + 228.0, &["Adaptive", "Dominant", "Vibrant"], st.set.cover_mode.min(2) as usize) { st.set.cover_mode = i as u8; st.save_soon(); }
    ui.text_in(x, c.y + 276.0, cw, ["Four colours from the artwork, as they are", "Mostly the cover’s main colour, in different depths", "The same colours, turned up"][st.set.cover_mode.min(2) as usize], BODY, s.ink3);
    let c = c2;
    panel(ui, c);
    let x = c.x + 22.0;
    ui.text(x, c.y + 18.0, "Interface", TITLE, s.ink);
    ui.text(x, c.y + 58.0, "Surfaces", HEAD, s.ink);
    let names: Vec<&str> = SURFACES.iter().map(|x| x.0).collect();
    let (hit, sw) = ui.segments(id("surf", 0), x, c.y + 82.0, &names, st.set.surface.min(2));
    if let Some(i) = hit { st.set.surface = i; st.save_soon(); }
    ui.text_in(x + sw + 14.0, c.y + 91.0, cw - sw - 14.0, SURFACES[st.set.surface.min(2)].1, BODY, s.ink3);
    // Applied when let go, so the slider does not run away from the pointer.
    let v = st.more.scale_drag.unwrap_or(st.set.ui_scale);
    if let Some(v) = dial(ui, "uis", rect(x, c.y + 140.0, cw, 40.0), "Interface size", &format!("{:.0} %", v * 100.0), (v - 0.8) / 0.7) { st.more.scale_drag = Some(((0.8 + v * 0.7) * 20.0).round() / 20.0); }
    if !ui.inp.down { if let Some(v) = st.more.scale_drag.take() { st.set.ui_scale = v; st.save_soon(); } }
    if switch(ui, "hdr", rect(x, c.y + 204.0, cw, 50.0), "Tint page titles", "Large headings take a hint of the cover’s colour", st.set.header_tint).0 { st.set.header_tint = !st.set.header_tint; st.save_soon(); }
    if switch(ui, "rm", rect(x, c.y + 270.0, cw, 50.0), "Reduce motion", "Stops the drift, the beat pulses and the leaning sleeve", st.set.reduce_motion).0 { st.set.reduce_motion = !st.set.reduce_motion; st.save_soon(); }
    y += used;
    y - y0
}

/// Beats on the trackpad.
#[cfg(target_os = "macos")]
fn haptics(ui: &mut Ui, st: &mut State, r: Rect, y: f32) -> f32 {
    use std::sync::atomic::Ordering::Relaxed;
    let s = ui.skin;
    let was = st.set.haptics;
    let mut f = was;
    let (x, w) = (r.x + 22.0, r.w - 44.0);
    let slim = w < 620.0;
    let c = rect(r.x, y, r.w, if !f.on { 98.0 } else if slim { 362.0 } else { 262.0 });
    panel(ui, c);
    if switch(ui, "hap", rect(x, c.y + 20.0, w, 50.0), "Feel the beat", "Taps the trackpad in time with the music. Rest a finger on it to feel them.", f.on).0 { f.on = !f.on; }
    if was.on {
        let col = if slim { w } else { (w - 28.0) / 2.0 };
        let (bx, by) = if slim { (x, c.y + 176.0) } else { (x + col + 28.0, c.y + 90.0) };
        ui.text(x, c.y + 90.0, "What you feel", HEAD, s.ink);
        if let (Some(i), _) = ui.segments(id("hap-b", 0), x, c.y + 114.0, &["Bass", "Mids", "Treble", "Everything"], f.band.min(3) as usize) { f.band = i as u8; }
        ui.text(bx, by, "Strength", HEAD, s.ink);
        let (hit, sw) = ui.segments(id("hap-p", 0), bx, by + 24.0, &["Light", "Medium", "Strong"], f.power.min(2) as usize);
        if let Some(i) = hit { f.power = i as u8; }
        let ready = st.more.haptics.as_ref().is_some_and(|h| h.ready.load(Relaxed));
        if ui.chip(id("hap-t", 0), bx + sw + 10.0, by + 27.0, "Try it", false).0 { if let Some(h) = &st.more.haptics { h.try_it(); } }
        let dy = if slim { c.y + 254.0 } else { c.y + 176.0 };
        let dw = (w - 28.0) / 2.0;
        if let Some(v) = dial(ui, "hap-s", rect(x, dy, dw, 40.0), "How many beats", if f.sens < 0.3 { "Big ones" } else if f.sens > 0.7 { "All of them" } else { "Balanced" }, f.sens) { f.sens = (v * 20.0).round() / 20.0; }
        let at = if f.shift == 0 { "With the sound".to_string() } else { format!("{} ms {}", f.shift.abs(), if f.shift < 0 { "earlier" } else { "later" }) };
        if let Some(v) = dial(ui, "hap-m", rect(x + dw + 28.0, dy, dw, 40.0), "Timing", &at, (f.shift + 100) as f32 / 200.0) { f.shift = ((v * 40.0).round() as i32 - 20) * 5; }
        // Each light answers one real tap.
        let ly = dy + 62.0;
        if ready {
            let h = st.more.haptics.as_ref().map(|h| [0, 1, 2].map(|i| h.taps[i].load(Relaxed))).unwrap_or_default();
            let mut lx = x;
            for (i, l) in ["Bass", "Mids", "Treble"].iter().enumerate() {
                if f.band != 3 && f.band as usize != i { continue; }
                let g = 1.0 - ui.anim_from(id("hap-l", (i as u64) << 32 | h[i] as u64), if h[i] == 0 { 1.0 } else { 0.0 }, 1.0, NAV).clamp(0.0, 1.0);
                ui.fill(rect(lx + 1.0 - 2.0 * g, ly + 3.0 - 2.0 * g, 8.0 + 4.0 * g, 8.0 + 4.0 * g), 6.0, mix(a(s.ink, 0.2), s.accent, g));
                lx += 18.0 + ui.text(lx + 18.0, ly, l, style(Face::Text, 11.5), s.ink3) + 16.0;
            }
        } else { ui.text_in(x, ly, w, "No trackpad here can tap. It needs a MacBook with a Force Touch trackpad, or a Magic Trackpad.", style(Face::Text, 11.5), s.ink3); }
    }
    if f != was { st.set.haptics = f; st.link_haptics(); st.save_soon(); }
    c.h + 20.0
}

fn react(ui: &mut Ui, st: &mut State, r: Rect, y0: f32) -> f32 {
    let s = ui.skin;
    let mut y = y0;
    let c = rect(r.x, y, r.w, if st.set.backdrop { 236.0 } else { 104.0 });
    panel(ui, c);
    if switch(ui, "back", rect(c.x + 22.0, c.y + 20.0, c.w - 44.0, 50.0), "Animated background", "Lit by the artwork and moved by the music. When it is off, the theme’s own colour fills the window.", st.set.backdrop).0 { st.set.backdrop = !st.set.backdrop; st.save_soon(); }
    if st.set.backdrop {
        if let (Some(i), _) = chips(ui, "scene", rect(c.x + 22.0, c.y + 90.0, c.w - 44.0, 0.0), &SCENES, st.set.scene.min(9)) { st.set.scene = i; st.save_soon(); }
        if let Some(v) = dial(ui, "room", rect(c.x + 22.0, c.y + 172.0, c.w - 44.0, 40.0), "Artwork light", &format!("{:.0} %", st.set.room / 1.4 * 100.0), st.set.room / 1.4) { st.set.room = v * 1.4; st.save_soon(); }
    }
    y += c.h + 20.0;
    #[cfg(target_os = "macos")]
    { y += haptics(ui, st, r, y); }
    let half = pair(r, y, 1.0, 1.0).0.w;
    let names: Vec<&str> = lyrics::ORDER.iter().map(|i| lyrics::STYLES[*i].0).collect();
    let oy = chips_h(ui, half - 44.0, &names) - 36.0;
    let (c, c2, used) = pair(r, y, 300.0, 268.0 + oy.max(0.0));
    panel(ui, c);
    let (x, cw) = (c.x + 22.0, c.w - 44.0);
    ui.text(x, c.y + 18.0, "What moves it", TITLE, s.ink);
    if let (Some(i), _) = chips(ui, "foc", rect(x, c.y + 60.0, cw, 0.0), &["Bass", "Mids", "Treble", "Everything", "Voice"], st.set.focus.min(4) as usize) { st.set.focus = i as u8; st.save_soon(); }
    wrap(ui, x, c.y + 104.0, cw, ["Kick drums and bass lines", "Guitars, keys and the body of a song", "Cymbals, strings and air", "The whole band at once", "Where singing sits"][st.set.focus.min(4) as usize], BODY, s.ink3);
    if let Some(v) = dial(ui, "sens", rect(x, c.y + 142.0, cw, 40.0), "How strongly", &format!("{:.0} %", st.set.sens * 100.0), st.set.sens / 2.0) { st.set.sens = v * 2.0; st.save_soon(); }
    // The real signal, so the choice can be seen before leaving the page.
    let m = rect(x, c.b() - 90.0, cw, 66.0);
    let n = 48;
    let (lo, hi) = [(8, 56), (80, 170), (178, 250), (8, 250), (96, 158)][st.set.focus.min(4) as usize];
    for i in 0..n { let b = i * 250 / n; let v = st.listen.spec[b]; let h = 3.0 + v * 60.0; let on = b >= lo && b < hi; ui.fill(rect(m.x + i as f32 * m.w / n as f32, m.b() - h, m.w / n as f32 - 2.0, h), 2.0, if on { mix(s.accent, s.ink, st.listen.kick.min(1.0) * 0.4) } else { a(s.ink, 0.16) }); }
    let c = c2;
    panel(ui, c);
    let x = c.x + 22.0;
    ui.text(x, c.y + 18.0, "Lyrics", TITLE, s.ink);
    let ls = st.set.lyric_style.min(lyrics::STYLES.len() - 1);
    if let (Some(i), _) = chips(ui, "lys", rect(x, c.y + 60.0, cw, 0.0), &names, lyrics::ORDER.iter().position(|i| *i == ls).unwrap_or(0)) { st.set.lyric_style = lyrics::ORDER[i]; st.save_soon(); }
    ui.text_in(x, c.y + 100.0 + oy, cw, lyrics::STYLES[ls].1, BODY, s.ink3);
    if let Some(v) = dial(ui, "lysz", rect(x, c.y + 128.0 + oy, cw, 40.0), "Size", &format!("{:.0} %", st.set.lyric_size * 100.0), (st.set.lyric_size - 0.6) / 0.9) { st.set.lyric_size = 0.6 + ((v * 0.9) * 20.0).round() / 20.0; st.save_soon(); }
    ui.text(x, c.y + 184.0 + oy, "Readings above characters", BODY, s.ink); if ui.toggle(id("ruby", 0), c.r() - 64.0, c.y + 181.0 + oy, st.set.ruby) { st.set.ruby = !st.set.ruby; st.save_soon(); }
    ui.text(x, c.y + 218.0 + oy, "Translations below", BODY, s.ink); if ui.toggle(id("trans", 0), c.r() - 64.0, c.y + 215.0 + oy, st.set.translate) { st.set.translate = !st.set.translate; st.save_soon(); }
    y += used;
    let slim = r.w < 700.0;
    let c = rect(r.x, y, r.w, if slim { 192.0 } else { 128.0 });
    panel(ui, c);
    ui.text(c.x + 22.0, c.y + 18.0, "Mini player", TITLE, s.ink);
    let col = if slim { c.w - 44.0 } else { (c.w - 64.0) / 2.0 };
    if switch(ui, "mvis", rect(c.x + 22.0, c.y + 58.0, col, 50.0), "Live spectrum", "Show the sound moving inside the capsule", st.set.mini_vis).0 { st.set.mini_vis = !st.set.mini_vis; st.save_soon(); }
    let (x, my) = if slim { (c.x + 22.0, c.y + 122.0) } else { (c.x + 42.0 + col, c.y + 58.0) };
    if cfg!(target_os = "macos") { if switch(ui, "notch", rect(x, my, col, 50.0), "Pin to the notch", "Grows out of the notch, or the top edge on other screens", st.set.notch).0 { st.set.notch = !st.set.notch; st.save_soon(); } }
    else if switch(ui, "mauto", rect(x, my, col, 50.0), "Open when AO is minimised", "The capsule takes over until AO comes back", st.set.mini_auto).0 { st.set.mini_auto = !st.set.mini_auto; st.save_soon(); }
    y + c.h + 20.0 - y0
}

fn library(ui: &mut Ui, st: &mut State, r: Rect, y0: f32, cmd: &mut Vec<WinCmd>) -> f32 {
    use std::sync::atomic::Ordering::Relaxed;
    let s = ui.skin;
    let mut y = y0;
    ui.text(r.x, y, "Music folders", TITLE, s.ink);
    y += 40.0;
    let mut gone = None;
    for (i, f) in st.set.folders.clone().iter().enumerate() {
        let b = rect(r.x, y, r.w, 46.0);
        ui.card(b, 14.0, a(s.ink, 0.04), 0.0);
        ui.icon(Icon::Folder, b.x + 24.0, b.cy(), 18.0, s.ink2);
        ui.text_in(b.x + 46.0, b.y + 13.5, b.w - 110.0, &f.to_string_lossy(), BODY, s.ink);
        if ui.icon_button(id("rmf", i as u64), Icon::Close, b.r() - 26.0, b.cy(), 14.0, false) { gone = Some(i); }
        y += 52.0;
    }
    if let Some(i) = gone { let f = st.set.folders.remove(i); let left: Vec<Track> = st.lib.tracks.iter().filter(|t| !t.path.starts_with(&f) || st.set.folders.iter().any(|g| t.path.starts_with(g))).cloned().collect(); let _ = st.done_tx.send(Done::Scan(left)); st.save_soon(); }
    let (hit, w) = ui.pill(id("addf", 0), r.x, y + 6.0, Some(Icon::Plus), "Add folder", true);
    if hit { cmd.push(WinCmd::AddFolder); }
    if !st.set.folders.is_empty() { let l = if st.scanning.is_some() { "Reading…" } else { "Check for changes" }; if ui.pill(id("rescan", 0), r.x + w + 10.0, y + 6.0, Some(Icon::Refresh), l, false).0 { st.scan(); } }
    y += 74.0;
    const ART: &str = "Asks Apple’s public catalogue for the album, by title and artist. AO writes a copy, checks that the audio inside is identical, then puts it in place. If nothing matches well, the file is left alone and keeps AO’s own cover.";
    let grow = (ui.t.shape(ART, BODY, Some(r.w - 124.0)).h - ui.t.shape("A", BODY, None).h * 2.0).max(0.0);
    let c = rect(r.x, y, r.w, 372.0 + grow);
    panel(ui, c);
    let inner = rect(c.x + 22.0, c.y + 20.0, c.w - 44.0, 60.0);
    // Everything under the first explanation moves down with its length.
    let c = rect(c.x, c.y + grow, c.w, c.h - grow);
    let none = st.no_cover();
    if switch(ui, "art", inner, "Find missing artwork and save it in the files", ART, st.set.auto_art).0 {
        st.set.auto_art = !st.set.auto_art; st.save_soon();
        if st.set.auto_art { st.fetch_covers(); } else if let Some(j) = st.more.covers.take() { j.stop.store(true, Relaxed); }
    }
    let line = match &st.more.covers { Some(j) => { ui.moving = true; format!("Looking: {} of {}, {} found", j.done.load(Relaxed), j.total.load(Relaxed), j.good.load(Relaxed)) } None if none == 0 => "Every track has artwork".into(), None => format!("{} without artwork", count(none)) };
    ui.text(inner.x, inner.y + 66.0 + grow, &line, MONO, s.ink3);
    if switch(ui, "aly", rect(inner.x, c.y + 126.0, inner.w, 50.0), "Find lyrics by itself", "When a file has none, AO asks LRCLIB. It sends the title, artist, album and length.", st.set.auto_lyrics).0 { st.set.auto_lyrics = !st.set.auto_lyrics; st.save_soon(); if st.set.auto_lyrics && st.lyrics.is_none() { st.find_lyrics(); } }
    if switch(ui, "ch-on", rect(inner.x, c.y + 194.0, inner.w, 50.0), "Charts on the home page", "Loads the most played songs from Apple Music’s public list. Nothing about you is sent.", st.set.charts).0 { st.set.charts = !st.set.charts; st.save_soon(); if st.set.charts { st.load_charts(); } else { st.more.charts.clear(); } }
    if st.set.charts { let place = COUNTRIES.iter().find(|c| c.0 == st.set.country).map(|c| c.1).unwrap_or(""); let w = ui.t.width(place, style(Face::Medium, 12.0)) + 24.0; if ui.chip(id("set-c", 0), inner.r() - 60.0 - w, c.y + 192.0, place, false).0 { st.menu = Some(Menu::Pick { what: Pick::Country, at: ui.inp.mouse, items: COUNTRIES.iter().map(|c| c.1.to_string()).collect(), sel: COUNTRIES.iter().position(|c| c.0 == st.set.country) }); } }
    ui.text(inner.x, c.y + 262.0, "Loudness", HEAD, s.ink);
    ui.text_in(inner.x, c.y + 284.0, inner.w, "Measure every track once, so levels can be evened out by track or by album even when the files carry no gain tags", BODY, s.ink2);
    let l = match &st.more.measure { Some(j) => { ui.moving = true; format!("Measuring {} of {}. Stop", j.done.load(Relaxed), j.total.load(Relaxed)) } None => "Measure the library".into() };
    if ui.pill(id("measure", 0), inner.x, c.y + 312.0, None, &l, false).0 { st.measure_all(); }
    y += c.h + grow + 20.0;
    y - y0
}

/// A labelled text field. Returns true when it changed.
fn entry(ui: &mut Ui, k: &str, r: Rect, label: &str, v: &mut String, hint: &str, secret: bool) -> bool {
    let c = ui.skin.ink3;
    ui.text(r.x + 2.0, r.y, label, style(Face::Medium, 11.5), c);
    ui.secret = secret;
    ui.field(id(k, 0), rect(r.x, r.y + 18.0, r.w, 36.0), v, hint, None)
}

/// Copies of server music on this computer.
fn downloads(ui: &mut Ui, st: &mut State, r: Rect, y: f32, cmd: &mut Vec<WinCmd>) -> f32 {
    use ao_net::download::{bytes, State as Dl};
    let s = ui.skin;
    let items = st.more.down.items();
    let count = |f: &dyn Fn(&Dl) -> bool| items.iter().filter(|i| f(&i.state())).count();
    let (wait, good) = (count(&|x| *x == Dl::Waiting), count(&|x| *x == Dl::Done));
    // What is moving first, then what went wrong.
    let mut show: Vec<_> = items.iter().filter(|i| i.state() == Dl::Going).chain(items.iter().filter(|i| matches!(i.state(), Dl::Failed(_)))).cloned().collect();
    show.truncate(5);
    let limits: [(u32, &str); 5] = [(200, "200 MB"), (500, "500 MB"), (2000, "2 GB"), (4000, "4 GB"), (0, "Any size")];
    let names: Vec<&str> = limits.iter().map(|x| x.1).collect();
    let (x, w) = (r.x + 22.0, r.w - 44.0);
    let ch = chips_h(ui, w, &names);
    let c = rect(r.x, y, r.w, 176.0 + ch + if items.is_empty() { 0.0 } else { show.len() as f32 * 50.0 + 50.0 });
    panel(ui, c);
    ui.text(x, c.y + 18.0, "Downloads", TITLE, s.ink);
    ui.text_in(x, c.y + 48.0, w, "Keep server music here as the original files, and play it with no connection", BODY, s.ink2);
    let (hit, bw) = ui.chip(id("dl-dir", 0), x, c.y + 80.0, "Change folder", false);
    if hit { cmd.push(WinCmd::DownloadsTo); }
    ui.text_in(x + bw + 14.0, c.y + 87.0, w - bw - 14.0, &st.dl_dir().to_string_lossy(), style(Face::Mono, 11.0), s.ink3);
    ui.text(x, c.y + 126.0, "Largest single file", HEAD, s.ink);
    let sel = limits.iter().position(|l| l.0 == st.set.dl_max).unwrap_or(2);
    if let (Some(i), _) = chips(ui, "dl-max", rect(x, c.y + 152.0, w, 0.0), &names, sel) { st.set.dl_max = limits[i].0; st.dl_rules(); st.save_soon(); }
    if items.is_empty() { return c.h + 20.0; }
    let mut ry = c.y + 160.0 + ch;
    for i in &show {
        let b = rect(c.x + 12.0, ry, c.w - 24.0, 44.0);
        ui.fill(b, 12.0, a(s.ink, 0.04));
        let tw = b.w - 160.0;
        ui.text_in(b.x + 12.0, b.y + 5.0, b.w - 24.0 - if i.state() == Dl::Going { 136.0 } else { 0.0 }, &i.track.title, style(Face::Medium, 13.5), s.ink);
        match i.state() {
            Dl::Going => {
                let p = ui.anim(id("dl-p", i.track.id), i.part(), NAV).clamp(0.0, 1.0);
                ui.fill(rect(b.x + 12.0, b.y + 30.0, tw, 4.0), 2.0, a(s.ink, 0.1));
                ui.fill(rect(b.x + 12.0, b.y + 30.0, (tw * p).max(4.0), 4.0), 2.0, s.accent);
                let (g, t) = (i.meter.got.load(std::sync::atomic::Ordering::Relaxed), i.meter.total.load(std::sync::atomic::Ordering::Relaxed));
                ui.text_r(b.r() - 12.0, b.y + 14.0, &if t > 0 { format!("{} of {}", bytes(g), bytes(t)) } else { bytes(g) }, style(Face::Mono, 10.5), s.ink3);
            }
            Dl::Failed(e) => { ui.text_in(b.x + 12.0, b.y + 24.0, b.w - 24.0, &e.to_string(), style(Face::Text, 11.5), s.ink3); }
            _ => {}
        }
        ry += 50.0;
    }
    let live = items.iter().any(|i| matches!(i.state(), Dl::Waiting | Dl::Going));
    let failed: Vec<u64> = items.iter().filter(|i| matches!(i.state(), Dl::Failed(_))).map(|i| i.track.id).collect();
    let mut bx = x;
    if live { let (hit, w) = ui.chip(id("dl-stop", 0), bx, ry + 6.0, "Stop", false); if hit { st.more.down.stop(); } bx += w + 7.0; }
    else {
        if !failed.is_empty() { let (hit, w) = ui.chip(id("dl-again", 0), bx, ry + 6.0, "Try again", false); if hit { st.download(&failed); } bx += w + 7.0; }
        let (hit, w) = ui.chip(id("dl-clear", 0), bx, ry + 6.0, "Clear list", false); if hit { st.more.down.clear(); } bx += w + 7.0;
    }
    let words = [(good, "done"), (wait, "waiting"), (failed.len(), "not downloaded")].iter().filter(|x| x.0 > 0).map(|x| format!("{} {}", x.0, x.1)).collect::<Vec<_>>().join(", ");
    ui.text_in(bx + 8.0, ry + 12.0, c.r() - 22.0 - bx - 8.0, &words, BODY, s.ink2);
    c.h + 20.0
}

fn connect(ui: &mut Ui, st: &mut State, r: Rect, y0: f32, cmd: &mut Vec<WinCmd>) -> f32 {
    use ao_net::servers::Kind;
    let s = ui.skin;
    let mut y = y0;
    // Phone remote
    let c = rect(r.x, y, r.w, if st.more.remote.is_some() { 236.0 } else { 98.0 });
    panel(ui, c);
    let qr = st.more.qr.clone();
    let side = if st.more.remote.is_some() { 196.0 } else { 0.0 };
    if switch(ui, "rem", rect(c.x + 22.0, c.y + 20.0, c.w - 44.0 - side, 50.0), "Control from your phone", "Opens a small remote on your own network. Any phone or computer on the same Wi-Fi can use it with the code.", st.set.remote).0 { st.set.remote = !st.set.remote; st.link_remote(); st.save_soon(); }
    if let Some(rm) = &st.more.remote {
        let (url, pin, n) = (rm.url(), rm.sh.pin.clone(), rm.paired());
        ui.text(c.x + 22.0, c.y + 100.0, &url, style(Face::Mono, 14.0), s.ink);
        ui.text(c.x + 22.0, c.y + 132.0, "Code", BODY, s.ink3); ui.text(c.x + 66.0, c.y + 122.0, &pin, style(Face::Expanded, 24.0), s.accent);
        ui.text(c.x + 22.0, c.y + 174.0, &match n { 0 => "No devices paired yet".into(), 1 => "1 device paired".to_string(), n => format!("{n} devices paired") }, BODY, s.ink2);
        if n > 0 && ui.chip(id("rem-f", 0), c.x + 170.0, c.y + 170.0, "Forget them", false).0 { if let Some(r) = &st.more.remote { r.forget(); } }
        let b = rect(c.r() - 202.0, c.y + 20.0, 180.0, 180.0);
        ui.fill(b, 12.0, [1.0; 4]);
        let u = (b.w - 20.0) / qr.len().max(1) as f32;
        for (i, row) in qr.iter().enumerate() { let mut j = 0; while j < row.len() { if row[j] { let j0 = j; while j < row.len() && row[j] { j += 1; } ui.fill(rect(b.x + 10.0 + j0 as f32 * u, b.y + 10.0 + i as f32 * u, (j - j0) as f32 * u + 0.15, u + 0.15), 0.0, [0.0, 0.0, 0.0, 1.0]); } else { j += 1; } } }
    }
    y += c.h + 20.0;
    // Servers
    let nserv = st.more.servers.len();
    let c = rect(r.x, y, r.w, 254.0 + nserv as f32 * 50.0);
    panel(ui, c);
    ui.text(c.x + 22.0, c.y + 18.0, "Your music server", TITLE, s.ink);
    ui.text_in(c.x + 22.0, c.y + 48.0, c.w - 44.0, "Stream a collection you host yourself: Navidrome, any Subsonic server, or Jellyfin", BODY, s.ink2);
    let mut ry = c.y + 80.0;
    let mut act = None;
    for (i, v) in st.more.servers.iter().enumerate() {
        let b = rect(c.x + 12.0, ry, c.w - 24.0, 44.0);
        ui.fill(b, 12.0, a(s.ink, 0.04));
        ui.text_in(b.x + 12.0, b.y + 5.0, b.w - 220.0, &v.name, style(Face::Medium, 13.5), s.ink); ui.text_in(b.x + 12.0, b.y + 24.0, b.w - 220.0, &format!("{}, {}", v.user, v.url), style(Face::Text, 11.5), s.ink3);
        if ui.chip(id("sv-s", i as u64), b.r() - 190.0, b.y + 8.0, "Refresh", false).0 { act = Some((i, true)); }
        if ui.chip(id("sv-r", i as u64), b.r() - 110.0, b.y + 8.0, "Disconnect", false).0 { act = Some((i, false)); }
        ry += 50.0;
    }
    match act { Some((i, true)) => { let v = st.more.servers[i].clone(); st.server_sync(v); } Some((i, false)) => st.server_drop(i), None => {} }
    if let (Some(i), _) = ui.segments(id("sv-k", 0), c.x + 22.0, ry + 4.0, &["Subsonic, Navidrome", "Jellyfin"], (st.more.form.kind == Kind::Jellyfin) as usize) { st.more.form.kind = if i == 1 { Kind::Jellyfin } else { Kind::Subsonic }; }
    let fw = (c.w - 44.0 - 24.0) / 3.0;
    entry(ui, "sv-u", rect(c.x + 22.0, ry + 48.0, fw, 0.0), "Address", &mut st.more.form.url, "https://music.example.com", false);
    entry(ui, "sv-n", rect(c.x + 34.0 + fw, ry + 48.0, fw, 0.0), "User name", &mut st.more.form.user, "", false);
    entry(ui, "sv-p", rect(c.x + 46.0 + fw * 2.0, ry + 48.0, fw, 0.0), "Password, never stored", &mut st.more.pass, "", true);
    let (hit, w) = ui.pill(id("sv-go", 0), c.x + 22.0, ry + 110.0, None, if st.more.busy_server { "Working…" } else { "Connect" }, true);
    if hit && !st.more.busy_server { if st.more.form.url.trim().is_empty() || st.more.form.user.trim().is_empty() { st.more.note_server = "Fill in the address and user name first".into(); } else { st.server_connect(); } }
    ui.text_in(c.x + 38.0 + w, ry + 120.0, c.w - w - 70.0, &st.more.note_server.clone(), BODY, s.ink2);
    y += c.h + 20.0;
    if nserv > 0 || !st.more.down.items().is_empty() { y += downloads(ui, st, r, y, cmd); }
    // Scrobbling
    let (c1, c2, used) = pair(r, y, 330.0, 330.0);
    panel(ui, c1);
    let (x, cw) = (c1.x + 22.0, c1.w - 44.0);
    ui.text(x, c1.y + 18.0, "Scrobbling", TITLE, s.ink);
    let mut acc = st.more.accounts.clone();
    ui.text(x, c1.y + 58.0, "Last.fm", HEAD, s.ink);
    if !acc.lastfm_session.is_empty() {
        ui.text_in(x, c1.y + 80.0, cw - 60.0, &format!("Signed in as {}", acc.lastfm_user), BODY, s.ink2);
        if ui.toggle(id("lf-on", 0), c1.r() - 64.0, c1.y + 60.0, acc.lastfm_on) { acc.lastfm_on = !acc.lastfm_on; }
        if ui.chip(id("lf-out", 0), x, c1.y + 106.0, "Sign out", false).0 { acc.lastfm_session.clear(); acc.lastfm_on = false; }
    } else {
        entry(ui, "lf-k", rect(x, c1.y + 82.0, (cw - 10.0) / 2.0, 0.0), "API key", &mut acc.lastfm_key, "", false);
        entry(ui, "lf-s", rect(x + (cw + 10.0) / 2.0, c1.y + 82.0, (cw - 10.0) / 2.0, 0.0), "Shared secret", &mut acc.lastfm_secret, "", true);
        let ready = acc.lastfm_key.trim().len() == 32 && acc.lastfm_secret.trim().len() == 32;
        let (hit, w) = ui.chip(id("lf-in", 0), x, c1.y + 146.0, if st.more.last_token.is_some() { "Finish" } else if ready { "Sign in" } else { "Get a free key" }, ready);
        if hit { st.more.accounts = acc.clone(); if st.more.last_token.is_some() { st.lastfm_finish(); } else if ready { st.lastfm_begin(); } else { crate::more::open_url("https://www.last.fm/api/account/create"); } }
        let _ = w;
    }
    ui.text(x, c1.y + 192.0, "ListenBrainz", HEAD, s.ink);
    if ui.toggle(id("lb-on", 0), c1.r() - 64.0, c1.y + 192.0, acc.lb_on) { if acc.lb_on { acc.lb_on = false; } else if !acc.lb_token.trim().is_empty() { st.more.accounts = acc.clone(); st.lb_check(); } else { st.more.note_scrobble = "Paste your ListenBrainz token first".into(); } }
    entry(ui, "lb-t", rect(x, c1.y + 216.0, cw, 0.0), "User token", &mut acc.lb_token, "From your ListenBrainz settings page", true);
    ui.text_in(x, c1.y + 292.0, cw, &st.more.note_scrobble.clone(), BODY, s.ink3);
    if acc != st.more.accounts { st.more.accounts = acc; st.save_accounts(); }
    // Discord
    panel(ui, c2);
    let x = c2.x + 22.0;
    let mut p = st.set.presence.clone();
    ui.text(x, c2.y + 18.0, "Discord", TITLE, s.ink);
    if ui.toggle(id("dc-on", 0), c2.r() - 64.0, c2.y + 22.0, p.on) { p.on = !p.on; }
    ui.text_in(x + 100.0, c2.y + 25.0, cw - 170.0, &st.more.note_discord.clone(), BODY, s.ink3);
    let hw = (cw - 10.0) / 2.0;
    entry(ui, "dc-id", rect(x, c2.y + 54.0, hw, 0.0), "Application ID", &mut p.app_id, "From discord.com/developers", false);
    entry(ui, "dc-1", rect(x + hw + 10.0, c2.y + 54.0, hw, 0.0), "First line", &mut p.line1, "{title}", false);
    entry(ui, "dc-2", rect(x, c2.y + 116.0, hw, 0.0), "Second line", &mut p.line2, "{artist}", false);
    entry(ui, "dc-3", rect(x + hw + 10.0, c2.y + 116.0, hw, 0.0), "On hover", &mut p.hover, "{album} · {format}", false);
    let mut fx = x;
    for (k, l, v) in [("dc-c", "Cover", &mut p.cover), ("dc-e", "Time", &mut p.elapsed), ("dc-b", "Quality badge", &mut p.badge), ("dc-p", "While paused", &mut p.paused)] { let (hit, w) = ui.chip(id(k, 0), fx, c2.y + 186.0, l, *v); if hit { *v = !*v; } fx += w + 6.0; }
    if let Some(n) = st.playing_now() { ui.text(x, c2.y + 230.0, "Friends will see", style(Face::Medium, 11.5), s.ink3); ui.text_in(x, c2.y + 248.0, cw, &ao_net::discord::fill(&p.line1, &n), HEAD, s.ink); ui.text_in(x, c2.y + 268.0, cw, &ao_net::discord::fill(&p.line2, &n), BODY, s.ink2); }
    ui.text_in(x, c2.y + 296.0, cw, "Also: {year} {genre} {path} {output} {lyric} {eq}", style(Face::Mono, 10.5), s.ink3);
    if p != st.set.presence { let was = st.set.presence.on; st.set.presence = p; st.save_soon(); if st.set.presence.on != was { st.link_discord(); if !st.set.presence.on { st.more.note_discord = "Off".into(); } } }
    y += used;
    y - y0
}

/// "mod+shift+x" as it is written on this computer's keyboard.
pub fn key_text(k: &str) -> String {
    let mac = cfg!(target_os = "macos");
    if k.is_empty() { return "None".into(); }
    let v: Vec<String> = k.split('+').map(|p| match p { "mod" => if mac { "⌘" } else { "Ctrl" }.into(), "alt" => if mac { "⌥" } else { "Alt" }.into(), "shift" => if mac { "⇧" } else { "Shift" }.into(), "left" => "←".into(), "right" => "→".into(), "up" => "↑".into(), "down" => "↓".into(), "space" => "Space".into(), x => x.to_uppercase() }).collect();
    v.join(if mac { " " } else { " + " })
}
fn keys(ui: &mut Ui, st: &mut State, r: Rect, y0: f32) -> f32 {
    let s = ui.skin;
    let mut y = y0;
    ui.text(r.x, y, "Click a shortcut, then press the keys you want. Backspace clears it, Escape keeps the old one.", BODY, s.ink2);
    y += 36.0;
    let half = (r.w - 20.0) / 2.0;
    let n = ACTIONS.len().div_ceil(2);
    for (i, (act, label, def)) in ACTIONS.iter().enumerate() {
        let b = rect(r.x + (i / n) as f32 * (half + 20.0), y + (i % n) as f32 * 44.0, half, 40.0);
        ui.fill(b, 12.0, a(s.ink, 0.04));
        ui.text(b.x + 16.0, b.y + 11.0, label, style(Face::Medium, 13.0), s.ink);
        let wait = st.more.catch_key.as_deref() == Some(act);
        let k = st.key_for(act);
        let t = if wait { "Press keys…".to_string() } else { key_text(&k) };
        let w = ui.t.width(&t, style(Face::Medium, 12.0)) + 24.0;
        if ui.chip(id("key", i as u64), b.r() - w - 8.0, b.y + 6.0, &t, wait).0 { st.more.catch_key = if wait { None } else { Some(act.to_string()) }; ui.focus = None; }
        if k != *def && !wait && ui.icon_button(id("key-r", i as u64), Icon::Refresh, b.r() - w - 26.0, b.cy(), 13.0, false) { st.set.keys.remove(*act); st.save_soon(); }
    }
    y += n as f32 * 44.0 + 16.0;
    if ui.pill(id("key-all", 0), r.x, y, None, "Put all shortcuts back", false).0 { st.set.keys.clear(); st.save_soon(); }
    y + 60.0 - y0
}

fn backup(ui: &mut Ui, r: Rect, y0: f32, cmd: &mut Vec<WinCmd>) -> f32 {
    let s = ui.skin;
    let c = rect(r.x, y0, r.w, 190.0);
    panel(ui, c);
    ui.text(c.x + 22.0, c.y + 18.0, "Settings, playlists, favourites and ratings", TITLE, s.ink);
    wrap(ui, c.x + 22.0, c.y + 54.0, c.w - 44.0, "One file you can keep or carry to another computer. Tracks are matched there by title and artist, so it works even when the folders differ. Accounts, tokens and passwords are left out on purpose.", BODY, s.ink2);
    let (hit, w) = ui.pill(id("bk-s", 0), c.x + 22.0, c.y + 124.0, Some(Icon::Save), "Save a backup", true);
    if hit { cmd.push(WinCmd::Backup); }
    if ui.pill(id("bk-r", 0), c.x + 32.0 + w, c.y + 124.0, None, "Restore from a file", false).0 { cmd.push(WinCmd::Restore); }
    210.0
}

use crate::more::{MAKER, REPO, SITE};
fn about(ui: &mut Ui, st: &mut State, r: Rect, y0: f32, cmd: &mut Vec<WinCmd>) -> f32 {
    let s = ui.skin;
    let mut y = y0;
    ui.icon(Icon::Logo, r.x + 50.0, y + 50.0, 100.0, [1.0; 4]);
    ui.icon(Icon::Word, r.x + 232.0, y + 34.0, 220.0, s.ink);
    ui.text(r.x + 124.0, y + 58.0, &format!("Version {}", env!("CARGO_PKG_VERSION")), style(Face::Medium, 14.0), s.ink2);
    ui.text(r.x + 124.0, y + 80.0, &ui.g.adapter.clone(), MONO, s.ink3);
    y += 130.0;
    let notes = st.more.release.as_ref().map(|r| r.notes.clone()).unwrap_or_default();
    let z = ui.t.shape(notes.trim(), style(Face::Text, 13.0).lead(1.5), Some(r.w - 44.0));
    let nh = if notes.trim().is_empty() { 0.0 } else { z.h + 50.0 };
    let c = rect(r.x, y, r.w, 142.0 + nh);
    panel(ui, c);
    let new = st.more.release.as_ref().is_some_and(|r| ao_net::update::newer(&r.version, env!("CARGO_PKG_VERSION")));
    let has_file = st.more.release.as_ref().is_some_and(|r| r.file.is_some());
    let ready = st.more.update_file.is_some();
    let far = st.more.update_at.map(|_| st.more.update_far.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0);
    ui.text(c.x + 22.0, c.y + 20.0, "Updates", TITLE, s.ink);
    let l = if ready { "Install and restart" } else if far.is_some() { "Downloading…" } else if new && has_file { "Download" } else if new { "Open the release" } else { "Check now" };
    let w = ui.t.width(l, style(Face::Medium, 13.0)) + 44.0;
    let hit = ui.pill(id("upd", 0), c.r() - w - 16.0, c.y + 24.0, None, l, new || ready).0;
    if hit {
        if ready { cmd.push(WinCmd::Update); } else if far.is_some() {} else if new && has_file { st.get_update(); }
        else if new { if let Some(r) = &st.more.release { crate::more::open_url(&r.page); } } else { st.check_update(true); }
    }
    let note = match far { Some(f) => format!("Downloading version {}, {:.0}%", st.more.release.as_ref().map(|r| r.version.as_str()).unwrap_or(""), f * 100.0), None if st.more.note_update.is_empty() => "New versions come from AO's page on GitHub, and each one is checked before it is used".into(), None => st.more.note_update.clone() };
    ui.text_in(c.x + 22.0, c.y + 51.0, c.w - w - 60.0, &note, BODY, s.ink2);
    if let Some(f) = far { let b = rect(c.x + 22.0, c.y + 78.0, c.w - 44.0, 4.0); ui.fill(b, 2.0, a(s.ink, 0.12)); let v = ui.anim(id("upd-bar", 0), f, GLIDE).clamp(0.0, 1.0); ui.fill(rect(b.x, b.y, (b.w * v).max(4.0), 4.0), 2.0, s.accent); ui.moving = true; }
    if switch(ui, "upd-a", rect(c.x + 22.0, c.y + 92.0, c.w - 44.0, 30.0), "Look for updates when AO starts", "", st.set.check_updates).0 { st.set.check_updates = !st.set.check_updates; st.save_soon(); }
    if nh > 0.0 { section(ui, c.x + 22.0, c.y + 146.0, "What changed"); ui.run(&z, c.x + 22.0, c.y + 168.0, s.ink2, 1.0); }
    y += c.h + 24.0;
    // Made by
    let c = rect(r.x, y, r.w, 128.0);
    let q = ui.button(id("maker", 0), c);
    let h = ui.on(id("maker", 1), q.hover);
    panel(ui, c);
    if h > 0.01 { ui.fill(c, 18.0, a(s.ink, 0.04 * h)); }
    ui.text(c.x + 22.0, c.y + 20.0, "Made by", BODY, s.ink2);
    ui.text(c.x + 21.0, c.y + 41.0, MAKER, style(Face::Expanded, 30.0), s.ink);
    let owner = REPO.split('/').next().unwrap_or("");
    ui.text_in(c.x + 22.0, c.y + 89.0, c.w - 44.0, &format!("Idea, direction, brand and design. github.com/{owner}"), BODY, s.ink2);
    ui.icon(Icon::Link, c.r() - 34.0, c.y + 34.0, 18.0, mix(s.ink3, s.ink, h));
    if q.clicked { crate::more::open_url(&format!("https://github.com/{owner}")); }
    y += c.h + 14.0;
    let mut x = r.x;
    for (i, (l, u)) in [("Source code", format!("https://github.com/{REPO}")), ("Report a problem", format!("https://github.com/{REPO}/issues")), ("Website", SITE.to_string())].into_iter().enumerate() {
        let (hit, w) = ui.pill(id("about-l", i as u64), x, y, None, l, false);
        if hit { crate::more::open_url(&u); }
        x += w + 10.0;
    }
    y += 70.0;
    ui.text(r.x, y, "Made with", TITLE, s.ink);
    y += 30.0;
    ui.text_in(r.x, y, r.w, "Click any of them to see where it comes from", BODY, s.ink3);
    y += 32.0;
    let cols = if r.w > 700.0 { 2 } else { 1 };
    let cw = (r.w - 14.0 * (cols - 1) as f32) / cols as f32;
    for (g, (name, all)) in CREDITS.iter().enumerate() {
        section(ui, r.x, y, name);
        y += 24.0;
        for (i, (n, u, l)) in all.iter().enumerate() {
            let c = rect(r.x + (i % cols) as f32 * (cw + 14.0), y + (i / cols) as f32 * 62.0, cw, 54.0);
            let k = (g * 100 + i) as u64;
            let q = ui.button(id("with", k), c);
            let h = ui.on(id("with-h", k), q.hover);
            ui.card(c, 13.0, a(s.ink, 0.035 + 0.045 * h), 0.0);
            ui.text_in(c.x + 16.0, c.y + 9.0, c.w - 60.0, n, style(Face::Medium, 13.5), s.ink);
            ui.text_in(c.x + 16.0, c.y + 28.0, c.w - 60.0, l, style(Face::Text, 12.0), s.ink3);
            ui.icon(Icon::Link, c.r() - 24.0, c.cy(), 15.0, mix(a(s.ink3, 0.6), s.ink, h));
            if q.clicked { crate::more::open_url(u); }
        }
        y += all.len().div_ceil(cols) as f32 * 62.0 + 18.0;
    }
    if ui.pill(id("lic", 0), r.x, y, None, "Every component and its licence", false).0 { crate::more::open_licences(); }
    y += 56.0;
    y += wrap(ui, r.x, y, r.w, "Aural Overdrive is free software under the GNU General Public License, version 3.", BODY, s.ink3) + 30.0;
    y - y0
}
/// Name, address, what it does here and its licence.
type Credit = (&'static str, &'static str, &'static str);
const CREDITS: [(&str, &[Credit]); 6] = [
    ("Sound", &[
        ("Symphonia", "https://github.com/pdeljanov/Symphonia", "Decodes FLAC, ALAC, MP3, AAC, Vorbis and WAV. MPL 2.0"),
        ("FFmpeg", "https://github.com/FFmpeg/FFmpeg", "Only if you installed it, for other formats. LGPL 2.1"),
        ("RealFFT", "https://github.com/HEnquist/realfft", "The mathematics behind every spectrum. MIT"),
        ("sofar", "https://github.com/andreiltd/sofar", "Reads SOFA head measurements. MIT or Apache 2.0"),
        ("wasapi-rs", "https://github.com/HEnquist/wasapi-rs", "Sound output on Windows. MIT"),
        ("Lofty", "https://github.com/Serial-ATA/lofty-rs", "Reads and writes tags. MIT or Apache 2.0"),
    ]),
    ("Drawing", &[
        ("wgpu", "https://github.com/gfx-rs/wgpu", "Draws everything you see. MIT or Apache 2.0"),
        ("winit", "https://github.com/rust-windowing/winit", "Windows, mouse and keyboard. Apache 2.0"),
        ("cosmic-text", "https://github.com/pop-os/cosmic-text", "Sets the type. MIT or Apache 2.0"),
        ("resvg", "https://github.com/linebender/resvg", "Icons and the logo. MIT or Apache 2.0"),
        ("image", "https://github.com/image-rs/image", "Reads artwork. MIT or Apache 2.0"),
        ("bytemuck", "https://github.com/Lokathor/bytemuck", "Hands data to the graphics card. Zlib, MIT or Apache 2.0"),
        ("pollster", "https://github.com/zesterer/pollster", "Waits for the graphics card. MIT or Apache 2.0"),
    ]),
    ("Your computer", &[
        ("souvlaki", "https://github.com/Sinono3/souvlaki", "Media keys and Now Playing. MIT"),
        ("rfd", "https://github.com/PolyMeilex/rfd", "Open and save windows. MIT"),
        ("arboard", "https://github.com/1Password/arboard", "Copy and paste. MIT or Apache 2.0"),
        ("objc2", "https://github.com/madsmtm/objc2", "Talks to macOS. MIT"),
        ("windows-rs", "https://github.com/microsoft/windows-rs", "Talks to Windows. MIT or Apache 2.0"),
        ("dirs", "https://github.com/soc/dirs-rs", "Finds your folders. MIT or Apache 2.0"),
        ("walkdir", "https://github.com/BurntSushi/walkdir", "Looks through music folders. MIT or Unlicense"),
    ]),
    ("Connections and data", &[
        ("ureq", "https://github.com/algesten/ureq", "Web requests. MIT or Apache 2.0"),
        ("native-tls", "https://github.com/rust-native-tls/rust-native-tls", "Uses your system's encryption. MIT or Apache 2.0"),
        ("Serde", "https://github.com/serde-rs/serde", "Settings and library files. MIT or Apache 2.0"),
        ("serde_json", "https://github.com/serde-rs/json", "The format they are kept in. MIT or Apache 2.0"),
        ("RustCrypto", "https://github.com/RustCrypto/hashes", "Checks updates and signs requests. MIT or Apache 2.0"),
        ("getrandom", "https://github.com/rust-random/getrandom", "Pairing codes. MIT or Apache 2.0"),
        ("qrcode", "https://github.com/kennytm/qrcode-rust", "The code your phone scans. MIT or Apache 2.0"),
        ("chrono", "https://github.com/chronotope/chrono", "Dates and times. MIT or Apache 2.0"),
        ("crossbeam", "https://github.com/crossbeam-rs/crossbeam", "Messages between threads. MIT or Apache 2.0"),
        ("parking_lot", "https://github.com/Amanieu/parking_lot", "Keeps threads in step. MIT or Apache 2.0"),
        ("unicode-rs", "https://github.com/unicode-rs/unicode-segmentation", "Words and scripts in lyrics. MIT or Apache 2.0"),
    ]),
    ("Services", &[
        ("LRCLIB", "https://github.com/tranxuanthang/lrclib", "Lyrics, contributed by its community"),
        ("Apple Music charts", "https://rss.marketingtools.apple.com", "Charts and missing artwork. Covers belong to their owners"),
    ]),
    ("Typefaces", &[
        ("Archivo", "https://github.com/Omnibus-Type/Archivo", "Titles. SIL Open Font Licence"),
        ("Inter", "https://github.com/rsms/inter", "Text. SIL Open Font Licence"),
        ("JetBrains Mono", "https://github.com/JetBrains/JetBrainsMono", "Readouts. SIL Open Font Licence"),
    ]),
];
