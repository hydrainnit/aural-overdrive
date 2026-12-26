//! The full-screen player: sleeve, lyrics and scopes over the artwork's own light.
use super::{shell::WinCmd, *};

pub fn page(ui: &mut Ui, st: &mut State, np: f32, cmd: &mut Vec<WinCmd>) {
    let Some(t) = st.now.and_then(|i| st.lib.get(i)).cloned() else { st.open = false; return };
    // The queue pushes the player aside instead of covering it.
    let q = ui.anim(id("np-panel", 0), st.panel as u8 as f32, GLIDE).clamp(0.0, 1.0);
    let (w, h) = (ui.w - 340.0 * q, ui.h);
    let s = ui.skin;
    let n = st.clock();
    // Controls step back when nobody is touching them.
    if ui.inp.mouse != ui.inp.press_at { ui.inp.press_at = ui.inp.mouse; st.idle = 0.0; } else { st.idle += ui.dt; }
    let show = ui.anim(id("np-ui", 0), (st.idle < 3.2 || n.state != ao_engine::PlayState::Playing || ui.still) as u8 as f32, GLIDE).clamp(0.0, 1.0);
    let base = ui.fade;
    let rise = 40.0 * (1.0 - np);
    let foot = 132.0;
    let mode = st.set.stage.min(3);
    let body = rect(64.0, 78.0 + rise, w - 128.0, h - 78.0 - foot);
    let has = st.lyrics.is_some();

    for m in 0..4usize {
        let k = ui.anim(id("np-mode", m as u64), (m == mode) as u8 as f32, GLIDE).clamp(0.0, 1.0);
        if k < 0.01 { continue; }
        ui.fade = base * k;
        match m {
            0 => sleeve(ui, st, &t, body, n.secs, has),
            1 => {
                let ls = st.set.lyric_style.min(lyrics::STYLES.len() - 1);
                if ls == 0 { scope::draw(ui, st, 5, body, 0.45); }
                match st.lyrics.clone() {
                    Some(l) => lyrics::draw(ui, st, ls, &l, body.pad(0.0, 0.0, 0.0, 40.0), n.secs),
                    None => { scope::draw(ui, st, st.set.vis.min(scope::MODES.len() - 1), body.pad(0.0, 0.0, 0.0, 70.0), 0.9); no_lyrics(ui, st, body.cx(), body.b() - 58.0, true); }
                }
                if st.lyrics.as_ref().is_some_and(|l| l.synced) {
                    ui.fade = base * k * show;
                    let ws: f32 = lyrics::STYLES.iter().map(|x| ui.t.width(x.0, style(Face::Medium, 12.0)) + 30.0).sum();
                    let mut x = w / 2.0 - ws / 2.0;
                    for (i, (name, _)) in lyrics::STYLES.iter().enumerate() { let (hit, cw) = ui.chip(id("ly-style", i as u64), x, body.b() - 30.0, name, ls == i); if hit { st.set.lyric_style = i; st.save_soon(); } x += cw + 6.0; }
                }
            }
            2 => {
                scope::draw(ui, st, st.set.vis.min(scope::MODES.len() - 1), body.pad(0.0, 10.0, 0.0, 86.0), 1.0);
                ui.fade = base * k * show;
                scope::chips(ui, st, w / 2.0, body.b() - 44.0, body.w);
            }
            _ => info(ui, st, &t, body),
        }
    }

    // Top bar
    ui.fade = base * show;
    let left = if cfg!(target_os = "macos") { 100.0 } else { 40.0 };
    if ui.icon_button(id("np-close", 0), Icon::Back, left, 34.0, 20.0, false) { st.open = false; }
    let labels = ["Sleeve", "Lyrics", "Scopes", "Info"];
    let tw: f32 = labels.iter().map(|l| ui.t.width(l, style(Face::Medium, 12.5)) + 28.0).sum::<f32>() + 6.0;
    if let (Some(i), _) = ui.segments(id("np-tab", 0), (w - tw) / 2.0, 17.0, &labels, mode) { st.set.stage = i; st.save_soon(); }
    let rx = w - if cfg!(windows) { 170.0 } else { 40.0 };
    if ui.icon_button(id("np-full", 0), Icon::Expand, rx, 34.0, 18.0, false) { cmd.push(WinCmd::Fullscreen); }
    if ui.icon_button(id("np-q", 0), Icon::Queue, rx - 40.0, 34.0, 18.0, st.panel) { st.panel = !st.panel; }
    if ui.icon_button(id("np-mini", 0), Icon::Mini, rx - 80.0, 34.0, 18.0, false) { cmd.push(WinCmd::Mini); }

    // Transport
    let y = h - foot + 6.0 + rise;
    ui.fade = base * (0.35 + 0.65 * show);
    let wr = rect(64.0 + 56.0, y, w - 128.0 - 112.0, 46.0);
    ui.text(64.0, wr.cy() - 7.6, &clock(n.secs), MONO, s.ink2);
    ui.text_r(w - 64.0, wr.cy() - 7.6, &format!("-{}", clock(n.duration - n.secs)), MONO, s.ink3);
    wave(ui, st, id("np-seek", 0), wr, &t, n.secs, n.duration);
    ui.fade = base * show;
    let cy = y + 82.0;
    if ui.icon_button(id("np-shuf", 0), Icon::Shuffle, w / 2.0 - 132.0, cy, 19.0, st.queue.shuffle) { st.set_shuffle(); }
    if ui.icon_button(id("np-prev", 0), Icon::Prev, w / 2.0 - 72.0, cy, 25.0, false) { st.prev(); }
    play_disc(ui, st, id("np-play", 0), w / 2.0, cy, 58.0);
    if ui.icon_button(id("np-next", 0), Icon::Next, w / 2.0 + 72.0, cy, 25.0, false) { st.next(); }
    let rep = st.queue.repeat;
    if ui.icon_button(id("np-rep", 0), if rep == crate::player::Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, w / 2.0 + 132.0, cy, 19.0, rep != crate::player::Repeat::Off) { st.cycle_repeat(); }
    // Left: whose song this is; in the sleeve view the title is already on the page.
    if mode != 0 {
        let c = rect(64.0, cy - 24.0, 48.0, 48.0);
        ui.art(art_key(&t), c, 8.0, 1.0);
        ui.text_in(c.r() + 14.0, cy - 20.0, w / 2.0 - 420.0, &t.title, HEAD, s.ink);
        ui.text_in(c.r() + 14.0, cy + 1.0, w / 2.0 - 420.0, &show_artists(&t.artist), BODY, s.ink2);
    }
    // Format and verdict share one centre line.
    shell::fmt_badge(ui, st, &t, if mode == 0 { 122.0 } else { w / 2.0 - 232.0 }, cy - 21.0, true);
    let liked = st.liked(t.id);
    if ui.icon_button(id("np-like", 0), if liked { Icon::HeartOn } else { Icon::Heart }, w - 216.0, cy, 20.0, false) { st.like(t.id); }
    if ui.icon_button(id("np-mute", 0), if st.set.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, w - 176.0, cy, 19.0, false) { st.mute(); }
    shell::volume(ui, st, id("np-vol", 0), rect(w - 152.0, cy - 8.0, 88.0, 16.0));
    if w > 1050.0 && ui.icon_button(id("np-sleep", 0), Icon::Moon, w - 254.0, cy, 18.0, st.more.sleep.is_some()) { shell::sleep_menu(ui, st); }
    ui.fade = base;
}

fn sleeve(ui: &mut Ui, st: &mut State, t: &Track, r: Rect, secs: f64, has: bool) {
    let s = ui.skin;
    let side = ui.anim(id("np-side", 0), has as u8 as f32, GLIDE).clamp(0.0, 1.0);
    // With lyrics the sleeve shares the space with its title below; without, the title takes the right side.
    let d_a = (r.h - 128.0).min(r.w * 0.42);
    let d_b = (r.h - 24.0).min(r.w * 0.46);
    let d = d_b + (d_a - d_b) * side;
    let c = rect(r.x, r.y + (r.h - d - 104.0 * side) / 2.0, d, d);
    let k = if st.set.reduce_motion { 0.0 } else { st.listen.kick };
    let (mut tx, mut ty) = browse::tilt(ui, c, st.set.reduce_motion);
    // A slow sway keeps the sleeve alive when the pointer is away.
    if !st.set.reduce_motion { let v = st.drift.get(); tx += (v * 0.43).sin() * 0.022; ty += (v * 0.31).cos() * 0.032; }
    let g = pal(st, 0);
    ui.glow(c.scale(0.98), 20.0, 60.0, a(g, 0.10 + 0.20 * k));
    ui.shadow(c, 20.0, 46.0, 26.0, 0.60);
    let m = ui.anim(id("hero", 0), st.hero_slot as f32, Spring { response: 1.1, damp: 1.0 }).clamp(0.0, 1.0);
    ui.hero(c.scale(1.0 + 0.016 * k), 18.0, (tx, ty), m, 1.0);
    let old = ui.fade;
    let e = ui.anim_from(id("np-title", t.id), 0.0, 1.0, GLIDE).clamp(0.0, 1.0);
    let up = t.title.to_uppercase();
    if side > 0.01 {
        ui.fade = old * side * e;
        let y = c.b() + 26.0;
        let mut size = 34.0;
        while size > 18.0 && ui.t.width(&up, style(Face::Expanded, size)) > d { size -= 2.0; }
        let run = ui.t.fit(&up, style(Face::Expanded, size).lead(1.15), d);
        ui.run(&run, c.x - 14.0 * (1.0 - e), y, s.ink, 1.0);
        ui.text_in(c.x, y + run.h + 5.0, d, &format!("{}   {}", show_artists(&t.artist), if t.album == t.title { "" } else { &t.album }), style(Face::Medium, 15.5), s.ink2);
        if let Some(l) = st.lyrics.clone() { lyrics::cascade(ui, st, &l, rect(c.r() + r.w * 0.07, r.y - 20.0, r.r() - c.r() - r.w * 0.07, r.h + 20.0), secs, (r.h * 0.052).clamp(28.0, 50.0) * st.set.lyric_size); }
    }
    if side < 0.99 {
        ui.fade = old * (1.0 - side) * e;
        let x = c.r() + 60.0;
        let w = r.r() - x;
        let mut size = 88.0;
        let run = loop { let z = ui.t.shape(&up, style(Face::Expanded, size).lead(1.0), Some(w)); let long = up.split_whitespace().map(|v| ui.t.width(v, style(Face::Expanded, size))).fold(0.0, f32::max); if (z.lines <= 4 && z.h < r.h * 0.52 && long <= w) || size <= 24.0 { break z; } size -= 4.0; };
        let y = r.cy() - (run.h + 130.0) / 2.0;
        ui.run(&run, x + 20.0 * (1.0 - e), y, s.ink, 1.0);
        ui.text_in(x, y + run.h + 14.0, w, &show_artists(&t.artist), style(Face::Medium, 20.0), s.ink2);
        ui.text_in(x, y + run.h + 44.0, w, &if t.year > 0 { format!("{}, {}", t.album, t.year) } else { t.album.clone() }, style(Face::Text, 15.0), s.ink3);
        no_lyrics(ui, st, x, y + run.h + 80.0, false);
    }
    ui.fade = old;
}

/// One quiet line. AO keeps looking by itself, so there is nothing to press.
fn no_lyrics(ui: &mut Ui, st: &mut State, x: f32, y: f32, centre: bool) {
    let c = ui.skin.ink3;
    let t = match st.lyrics_state {
        LyricState::Loading => { ui.moving = true; "Looking for lyrics" }
        LyricState::Ready => return,
        LyricState::Failed => "No connection. Lyrics will appear when there is one",
        LyricState::None if !st.set.auto_lyrics => "This file carries no lyrics",
        LyricState::None => "No lyrics found for this one",
    };
    // Said once, then out of the way.
    let e = ui.anim_from(id("ly-note", st.now.unwrap_or(0) ^ st.lyrics_state as u64), 0.0, 1.0, GLIDE).clamp(0.0, 1.0);
    if centre { ui.text_c(x, y + 10.0, t, BODY, a(c, e)); } else { ui.text(x, y + 10.0, t, BODY, a(c, e)); }
}

/// Everything known about the file and what happens to it on the way out.
fn info(ui: &mut Ui, st: &mut State, t: &Track, r: Rect) {
    let s = ui.skin;
    let w = r.w.min(1180.0);
    let r = rect(r.cx() - w / 2.0, r.y, w, r.h);
    let d = (r.h * 0.44).min(r.w * 0.26).min(320.0);
    let content = 640.0;
    ui.push_clip(r.pad(-10.0, -10.0, -10.0, 0.0), 24.0);
    let o = ui.scroll(id("info", t.id), r, content);
    let y0 = r.y + 10.0 - o;
    let c = rect(r.x, y0, d, d);
    ui.shadow(c, 16.0, 30.0, 14.0, 0.5);
    let m = ui.anim(id("hero", 0), st.hero_slot as f32, Spring { response: 1.1, damp: 1.0 }).clamp(0.0, 1.0);
    ui.hero(c, 16.0, (0.0, 0.0), m, 1.0);
    ui.text_in(c.x, c.b() + 18.0, d, &t.title, TITLE, s.ink);
    ui.text_in(c.x, c.b() + 50.0, d, &show_artists(&t.artist), style(Face::Medium, 15.0), s.ink2);
    shell::rating(ui, st, id("np-star", 0), c.x, c.b() + 92.0, t.id, 20.0);
    let plays = st.user.plays.get(&t.id).copied().unwrap_or(0);
    ui.text(c.x, c.b() + 118.0, &match plays { 0 => "Not played through yet".into(), 1 => "Played once".into(), n => format!("Played {n} times") }, BODY, s.ink3);
    let x = c.r() + 48.0;
    let cw = (r.r() - x - 40.0) / 2.0;
    let table = |ui: &mut Ui, x: f32, y: f32, head: &str, rows: &[(&str, String)]| -> f32 {
        section(ui, x, y, head);
        let mut y = y + 26.0;
        for (k, v) in rows.iter().filter(|r| !r.1.is_empty()) { ui.text(x, y, k, BODY, s.ink3); let z = ui.t.fit(v, style(Face::Medium, 13.0), cw - 112.0); ui.run(&z, x + cw - z.w, y, s.ink, 1.0); ui.fill(rect(x, y + 24.0, cw, 1.0), 0.0, a(s.ink, 0.07)); y += 32.0; }
        y + 18.0
    };
    let an = st.waves.get(&t.id).cloned();
    if let Some(p) = st.status.path.clone() {
        let (col, word) = shell::verdict_of(ui, &p);
        let rows = shell::facts(t, &p, an.as_deref());
        let y = table(ui, x, y0, "Signal", &rows);
        ui.text(x, y, word, style(Face::Semi, 13.5), col);
        let ch = if p.changes.is_empty() { vec!["Every sample arrives as it was recorded".to_string()] } else { p.changes.clone() };
        for (i, l) in ch.iter().chain(p.notes.iter()).take(7).enumerate() { ui.text_in(x, y + 24.0 + i as f32 * 21.0, cw, l, BODY, s.ink2); }
    } else { ui.text(x, y0, "Press play to see the signal", BODY, s.ink3); }
    let x = x + cw + 40.0;
    let num = |n: u32| if n > 0 { n.to_string() } else { String::new() };
    let y = table(ui, x, y0, "Recording", &[("Album", t.album.clone()), ("Album artist", show_artists(&t.album_artist)), ("Year", num(t.year)), ("Genre", t.genre.clone()), ("Track", num(t.track_no)), ("Length", clock(t.secs)), ("Size", if t.size > 0 { format!("{:.1} MB", t.size as f64 / 1e6) } else { String::new() })]);
    if let Some(b) = an.as_ref().filter(|b| b.bandwidth_hz > 0) {
        section(ui, x, y, "Content reaches");
        let top = (t.rate as f32 / 2.0).max(22_050.0);
        let f = b.bandwidth_hz as f32 / top;
        let bar = rect(x, y + 28.0, cw, 8.0);
        ui.fill(bar, 4.0, a(s.ink, 0.12)); ui.fill(rect(bar.x, bar.y, bar.w * f.min(1.0), 8.0), 4.0, s.accent);
        ui.text(x, y + 44.0, &format!("{:.1} kHz", b.bandwidth_hz as f32 / 1000.0), MONO, s.ink); ui.text_r(bar.r(), y + 44.0, &format!("room for {:.1}", top / 1000.0), MONO, s.ink3);
        // Only says what was measured, never what it means about where the file came from.
        if !t.lossy && !t.dsd && t.rate > 48_000 && b.bandwidth_hz < 23_000 { ui.text_in(x, y + 68.0, cw, "Nothing measured above the range of a CD in this file.", style(Face::Text, 12.0), s.ink3); }
    }
    if !t.remote() { ui.text_in(r.x, y0 + 590.0, r.w, &t.path.to_string_lossy(), style(Face::Mono, 10.5), s.ink3); }
    ui.pop_clip();
}
