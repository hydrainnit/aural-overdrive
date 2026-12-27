use super::*;
use crate::{gfx::Frame, more::{Pick, Sleep, SLEEP}, player::Repeat};

#[derive(Clone, PartialEq, Debug)]
pub enum WinCmd { Drag, Min, Max, Close, AddFolder, ImportEq, Fullscreen, Reveal(TrackId), ImportLists, ExportList(u64), ExportEq, Backup, Restore, Avatar, Head, Mini, Update, DownloadsTo }

/// Ways to arrange the player. Each is a different way of listening, and every skin works in all of them.
pub const LAYOUTS: [(&str, &str); 5] = [("Rail", "Navigation down the left, player below"), ("Crown", "Navigation across the top, named in full"), ("Deck", "Everything within reach along the bottom"), ("Studio", "The music stays beside you, always open"), ("Quiet", "Almost nothing but your library")];
pub const SURFACES: [(&str, &str); 3] = [("Glass", "Frosted panes that let the light through"), ("Solid", "Opaque, square and calm"), ("Line", "Fine outlines on open ground")];

fn page_rect(ui: &mut Ui, st: &State) -> Rect {
    let (w, h) = (ui.w, ui.h);
    let cap = if cfg!(windows) { 30.0 } else { 0.0 };
    let live = st.now.is_some();
    let (r, foot) = match st.set.layout {
        1 => (rect(44.0, 58.0, w - 88.0, h - 58.0), 130.0),
        2 => (rect(48.0, cap * 0.5, w - 96.0, h - cap * 0.5), if live { 172.0 } else { 100.0 }),
        3 => { let c = studio_w(w); (rect(c + 44.0, 44.0, w - c - 78.0, h - 44.0), 44.0) }
        4 => (rect(68.0, cap * 0.5, w - 136.0, h - cap * 0.5), 112.0),
        _ => (rect(106.0, 0.0, w - 136.0, h), 130.0),
    };
    ui.foot = foot;
    r
}
fn studio_w(w: f32) -> f32 { (w * 0.255).clamp(272.0, 372.0) }

/// Build one frame. Returns the uniforms for it and anything the window has to do.
pub fn draw(ui: &mut Ui, st: &mut State) -> (Frame, Vec<WinCmd>) {
    let mut cmd = Vec::new();
    st.now_pal();
    let theme = skin::load(&st.set.skin);
    ui.skin = dress(st, theme);
    ui.surface = st.set.surface.min(2);
    ui.head = if st.set.header_tint && st.now.is_some() && !st.pal.grey { mix(ui.skin.ink, skin::readable(&ui.skin, st.pal.c[0]), 0.72) } else { ui.skin.ink };
    let light = theme.light;
    let np = ui.anim(id("np", 0), st.open as u8 as f32, GLIDE).clamp(0.0, 1.0);
    let (w, h) = (ui.w, ui.h);
    st.listen.update(&st.engine, &ui.g, ui.dt);
    st.more.card = None;

    // Pages
    let r = page_rect(ui, st);
    if np < 0.995 {
        ui.level = 0;
        let e = ui.anim_from(id("page", st.view_n), 0.0, 1.0, GLIDE).clamp(0.0, 1.0);
        ui.fade = (1.0 - np * 1.6).max(0.0) * e;
        let dy = r.y + 22.0 * (1.0 - e);
        match st.view.clone() {
            View::Listen => home::home(ui, st, r, dy, &mut cmd),
            View::Library => browse::library(ui, st, r, dy, &mut cmd),
            View::Album(k) => browse::album(ui, st, r, dy, k),
            View::Artist(k) => browse::artist(ui, st, r, dy, k),
            View::Playlist(k) => browse::playlist(ui, st, r, dy, k, &mut cmd),
            View::Group(g, k) => browse::group(ui, st, r, dy, g, k),
            View::Search => browse::search(ui, st, r, dy),
            View::Scope => scope::page(ui, st, r),
            View::Sound => sound::page(ui, st, r, dy, &mut cmd),
            View::You => home::you(ui, st, r, dy, &mut cmd),
            View::Settings => settings::page(ui, st, r, dy, &mut cmd),
        }
    }
    // Full-screen player
    let borrow = light && st.set.backdrop;
    if np > 0.005 {
        ui.level = 1;
        ui.fade = ((np - 0.25) / 0.75).max(0.0);
        ui.block(rect(0.0, 0.0, w, h));
        let old = ui.skin;
        // Text sits over artwork light there, so light skins borrow the dark ink.
        if borrow { ui.skin = dress(st, skin::load("nightshift")); }
        now::page(ui, st, np, &mut cmd);
        ui.skin = old;
    }
    ui.level = 2;
    ui.dl.layer = 1;
    ui.fade = (1.0 - np * 1.4).max(0.0);
    if ui.fade > 0.0 { match st.set.layout {
        1 => { crown(ui, st, -90.0 * np); dock_at(ui, st, 20.0, 130.0 * np, &mut cmd); }
        2 => deck(ui, st, 180.0 * np, &mut cmd),
        3 => studio(ui, st, -400.0 * np, &mut cmd),
        4 => quiet(ui, st, 130.0 * np, &mut cmd),
        _ => { rail(ui, st, -96.0 * np); dock_at(ui, st, 96.0, 130.0 * np, &mut cmd); }
    } }
    ui.fade = 1.0;
    queue_panel(ui, st, np);
    ui.level = 3;
    ui.dl.layer = 2;
    info_card(ui, st);
    people(ui, st, &mut cmd);
    home::arrange(ui, st);
    menu(ui, st, &mut cmd);
    toasts(ui, st);
    if cfg!(windows) || std::env::var_os("AO_CAPTION").is_some() { caption(ui, &mut cmd, np); }
    // The empty strip at the top moves the window.
    if ui.inp.pressed && !ui.claimed && ui.inp.mouse.1 < 40.0 { cmd.push(if ui.inp.double { WinCmd::Max } else { WinCmd::Drag }); }

    if !st.listen.quiet || st.more.taps.len() > 0 { ui.moving = true; }
    (frame(ui, st, np, theme), cmd)
}

/// The skin with the listener's accent on it. Colours the artwork owns are never taken from here.
pub fn dress(st: &State, s: Skin) -> Skin { match st.set.accent_from { 1 if st.now.is_some() && !st.pal.grey => skin::tint(s, st.pal.c[0]), 2 => skin::tint(s, st.set.accent), _ => s } }

pub fn frame(ui: &mut Ui, st: &mut State, np: f32, theme: Skin) -> Frame {
    let light = theme.light;
    let target = st.pal.c;
    let mut pal = [[0.0; 4]; 4];
    for i in 0..4 { for c in 0..3 { pal[i][c] = ui.anim(id("pal", (i * 4 + c) as u64), target[i][c], SLOW); } }
    let m = ui.anim(id("hero", 0), st.hero_slot as f32, Spring { response: 1.1, damp: 1.0 }).clamp(0.0, 1.0);
    let room = ui.anim(id("room", 0), st.set.room * if st.now.is_some() { 1.0 } else { 0.55 }, SLOW);
    let amb = room * (0.62 + 0.5 * np) * if st.pal.grey { 0.62 } else { 1.0 };
    // With the animated background on, its ground is neutral and only the artwork colours it: a theme's own
    // colour never mixes into the light. With it off, the theme's colour is the background.
    let dark = skin::load("nightshift").bg;
    let ground = if !st.set.backdrop { theme.bg } else if light { let d = skin::load("daylight").bg; mix(d, dark, np) } else { dark };
    let bg = std::array::from_fn(|i| ui.anim(id("bg", i as u64), ground[i], GLIDE));
    let l = &st.listen;
    let k = if st.set.reduce_motion { 0.0 } else { 1.0 };
    let (ink, accent) = (ui.skin.ink, ui.skin.accent);
    let audio = [l.drive * k, l.mid * k, l.high * k, l.kick.min(1.4) * k];
    let head = l.head(); let level = l.level;
    Frame { size: [ui.w, ui.h], scale: ui.t.scale, time: ui.time, audio, pal, bg, ink, accent, misc: [np, (light && st.set.backdrop) as u8 as f32, head, m], amb: [amb, 0.004, st_clock(ui, st), level], opt: [st.set.scene as f32, !st.set.backdrop as u8 as f32, 0.0, 0.0], mask: [0.0; 4], mask2: [0.0; 4] }
}

/// The room drifts with the music and rests when it stops.
fn st_clock(ui: &mut Ui, st: &State) -> f32 {
    let v = ui.anim(id("drift", 0), if st.playing() && !st.set.reduce_motion { 1.0 } else { 0.0 }, SLOW);
    st.drift.set(st.drift.get() + ui.dt * v * (0.7 + st.listen.level * 0.9));
    st.drift.get()
}

const NAV_ITEMS: [(Icon, &str); 7] = [(Icon::Listen, "Listen"), (Icon::Library, "Library"), (Icon::Search, "Search"), (Icon::Scope, "Scopes"), (Icon::Sound, "Sound"), (Icon::Stats, "You"), (Icon::Gear, "Settings")];
fn nav_view(i: usize) -> View { [View::Listen, View::Library, View::Search, View::Scope, View::Sound, View::You, View::Settings][i].clone() }
fn nav_at(v: &View) -> usize { match v { View::Listen => 0, View::Library | View::Album(_) | View::Artist(_) | View::Playlist(_) | View::Group(..) => 1, View::Search => 2, View::Scope => 3, View::Sound => 4, View::You => 5, View::Settings => 6 } }
fn nav_go(ui: &mut Ui, st: &mut State, i: usize) { if i == 2 { ui.focus = Some(id("find", 0)); } st.go(nav_view(i)); }

/// The mark is the way home.
fn logo(ui: &mut Ui, st: &mut State, cx: f32, cy: f32, d: f32) {
    let q = ui.button(id("logo", 0), rect(cx - d * 0.6, cy - d * 0.6, d * 1.2, d * 1.2));
    let p = ui.anim(id("logo", 1), if q.held { 0.92 } else if q.hover { 1.07 } else { 1.0 }, SURGE);
    if ui.skin.light { let r = rect(cx - 18.5, cy - 18.5, 37.0, 37.0); ui.fill(r.scale(d / 40.0), 18.5 * d / 40.0, [0.035, 0.035, 0.04, 1.0]); }
    ui.icon(Icon::Logo, cx, cy, d, [1.0; 4]);
    if p > 1.001 { ui.outline(rect(cx - d * 0.58, cy - d * 0.58, d * 1.16, d * 1.16), d * 0.58, a(ui.skin.ink, (p - 1.0) * 4.0), 1.0); }
    if q.clicked { st.go(View::Listen); let k = id("page-scroll", st.view_n); ui.scroll_to(k, 0.0); }
}

/// A listener's own mark: a letter, a drawing or a picture.
pub fn face(ui: &mut Ui, p: &crate::more::Profile, c: Rect) {
    let hue = |h: f32, l: f32| { let c = ao_library::art::from_hsl((p.hue + h).rem_euclid(1.0), 0.72, l); [c[0], c[1], c[2], 1.0] };
    let r = c.h / 2.0;
    if p.kind == 2 && p.image != 0 { ui.art(p.image, c, r, 1.0); return; }
    if p.kind == 1 { ui.grad(c, r, hue(0.0, 0.40), hue(0.1, 0.20)); ui.icon([Icon::Disc, Icon::Listen, Icon::Scope, Icon::Moon, Icon::Star, Icon::Lyrics][p.style as usize % 6], c.cx(), c.cy(), (c.h * 0.56).round(), [1.0, 1.0, 1.0, 0.95]); return; }
    let l: String = p.name.trim().chars().next().map(|x| x.to_uppercase().collect()).unwrap_or("A".into());
    let put = |ui: &mut Ui, f: Face, k: f32, col: [f32; 4], dx: f32| { let st = style(f, c.h * k).lead(1.0); let z = ui.t.shape(&l, st, None); ui.run(&z, c.cx() - z.w / 2.0 + dx, c.cy() - z.h * 0.53, col, 1.0); };
    match p.style % 6 {
        0 => { ui.grad(c, r, hue(0.0, 0.58), hue(0.08, 0.36)); put(ui, Face::Expanded, 0.46, [1.0; 4], 0.0); }
        1 => { let i = ui.skin.ink; ui.outline(c, r, i, (c.h * 0.05).max(1.5)); put(ui, Face::Condensed, 0.66, i, 0.0); }
        2 => { ui.fill(c, r, hue(0.0, 0.16)); for i in 1..4 { ui.outline(c.scale(1.0 - i as f32 * 0.17), r, a(hue(0.0, 0.62), 0.35), 1.0); } put(ui, Face::Title, 0.50, hue(0.0, 0.80), 0.0); }
        3 => { ui.fill(c, r, hue(0.0, 0.85)); put(ui, Face::Stage, 0.56, hue(0.0, 0.18), 0.0); }
        4 => { ui.fill(c, r, [0.05, 0.05, 0.06, 1.0]); put(ui, Face::Condensed, 0.70, hue(0.0, 0.60), -c.h * 0.03); put(ui, Face::Condensed, 0.70, a(hue(0.45, 0.62), 0.75), c.h * 0.03); }
        _ => { ui.grad(c, r, hue(0.0, 0.56), hue(0.5, 0.52)); put(ui, Face::Mono, 0.46, [0.03, 0.03, 0.04, 1.0], 0.0); }
    }
}
fn me(ui: &mut Ui, st: &mut State, cx: f32, cy: f32, d: f32) {
    let c = rect(cx - d / 2.0, cy - d / 2.0, d, d);
    let q = ui.button(id("me", 0), c);
    let h = ui.on(id("me", 1), q.hover);
    let p = st.more.profiles.me().clone();
    face(ui, &p, c.scale(1.0 + 0.05 * h));
    if q.clicked { st.more.who = !st.more.who; st.more.name = p.name; }
}

fn rail(ui: &mut Ui, st: &mut State, dx: f32) {
    let top = if cfg!(target_os = "macos") { 46.0 } else { 14.0 };
    let r = rect(14.0 + dx, top, 64.0, ui.h - top - 14.0);
    ui.block(r);
    ui.glass(r, 26.0, 0.55, 0.0);
    logo(ui, st, r.cx(), r.y + 38.0, 40.0);
    let s = ui.skin;
    let sel = nav_at(&st.view);
    let y0 = r.y + 100.0;
    let at = |i: usize| if i == 6 { r.b() - 84.0 } else { y0 + i as f32 * 52.0 };
    let y = ui.anim(id("nav", 0), at(sel), NAV);
    ui.fill(rect(r.cx() - 22.0, y - 22.0, 44.0, 44.0), 15.0, a(s.accent, 0.14));
    ui.fill(rect(r.x + 1.0, y - 9.0, 3.0, 18.0), 1.5, s.accent);
    for (i, (ic, name)) in NAV_ITEMS.into_iter().enumerate() {
        let cy = at(i);
        let q = ui.button(id("nav", 1 + i as u64), rect(r.x + 6.0, cy - 25.0, 52.0, 50.0));
        let h = ui.on(id("navh", i as u64), q.hover);
        ui.icon(ic, r.cx(), cy, 22.0, if sel == i { s.accent } else { mix(s.ink3, s.ink, h) });
        if h > 0.01 {
            let st2 = style(Face::Medium, 12.0);
            let tw = ui.t.width(name, st2) + 20.0;
            let t = rect(r.r() + 10.0 - 6.0 * (1.0 - h), cy - 14.0, tw, 28.0);
            ui.fill(t, 9.0, a(s.raised, 0.97 * h)); ui.outline(t, 9.0, a(s.ink, 0.10 * h), 1.0);
            ui.text(t.x + 10.0, t.y + 6.0, name, st2, a(s.ink, h));
        }
        if q.clicked { nav_go(ui, st, i); }
    }
    me(ui, st, r.cx(), r.b() - 34.0, 36.0);
}

/// Named tabs in a row, with a marker that slides between them. Returns the width used.
fn tabs(ui: &mut Ui, st: &mut State, x: f32, cy: f32, max: f32, icons: bool) -> f32 {
    let s = ui.skin;
    let sel = nav_at(&st.view);
    let f = style(Face::Medium, 13.0);
    let names: Vec<f32> = NAV_ITEMS.iter().map(|n| ui.t.width(n.1, f)).collect();
    let full = names.iter().sum::<f32>() + 7.0 * if icons { 50.0 } else { 26.0 };
    let words = full <= max;
    let ws: Vec<f32> = names.iter().map(|w| if words { w + if icons { 50.0 } else { 26.0 } } else { 46.0 }).collect();
    let before = |i: usize| ws[..i].iter().sum::<f32>();
    let (tx, tw) = (ui.anim(id("tabs", 0), before(sel), NAV), ui.anim(id("tabs", 1), ws[sel], NAV));
    ui.fill(rect(x + tx, cy - 17.0, tw, 34.0), 17.0, a(s.accent, 0.14));
    for (i, (ic, name)) in NAV_ITEMS.into_iter().enumerate() {
        let b = rect(x + before(i), cy - 20.0, ws[i], 40.0);
        let q = ui.button(id("tab", i as u64), b);
        let h = ui.on(id("tabh", i as u64), q.hover);
        let c = if sel == i { s.accent } else { mix(s.ink2, s.ink, h) };
        if words { let mut tx = b.x + 13.0; if icons { ui.icon(ic, b.x + 21.0, cy, 17.0, c); tx = b.x + 36.0; } ui.text(tx, cy - 9.0, name, f, c); } else { ui.icon(ic, b.cx(), cy, 20.0, c); }
        if q.clicked { nav_go(ui, st, i); }
    }
    ws.iter().sum()
}

fn crown(ui: &mut Ui, st: &mut State, dy: f32) {
    let left = if cfg!(target_os = "macos") { 92.0 } else { 20.0 };
    let right = if cfg!(windows) { 158.0 } else { 20.0 };
    let r = rect(left, 10.0 + dy, ui.w - left - right, 52.0);
    ui.block(r);
    ui.glass(r, 26.0, 0.60, 0.0);
    logo(ui, st, r.x + 32.0, r.cy(), 34.0);
    tabs(ui, st, r.x + 62.0, r.cy(), r.w - 130.0, true);
    me(ui, st, r.r() - 28.0, r.cy(), 34.0);
}

fn deck(ui: &mut Ui, st: &mut State, dy: f32, cmd: &mut Vec<WinCmd>) {
    let live = st.now.is_some();
    let w = (ui.w - 40.0).min(1320.0);
    let h = if live { 134.0 } else { 58.0 };
    let r = rect((ui.w - w) / 2.0, ui.h - h - 16.0 + dy, w, h);
    ui.block(r);
    ui.glass(r, 26.0, 0.62, 0.0);
    if live { dock(ui, st, rect(r.x, r.y, r.w, 80.0), cmd); let c = a(ui.skin.ink, 0.08); ui.fill(rect(r.x + 18.0, r.y + 80.0, r.w - 36.0, 1.0), 0.0, c); }
    let cy = r.b() - if live { 27.0 } else { 29.0 };
    logo(ui, st, r.x + 34.0, cy, 32.0);
    let k = id("deck-w", 0);
    let x = r.cx() - match ui.anim_now(k) { v if v > 0.0 => v, _ => 600.0 } / 2.0;
    let used = tabs(ui, st, x, cy, r.w - 160.0, true);
    ui.anim_from(k, used, used, SNAP);
    me(ui, st, r.r() - 34.0, cy, 34.0);
}

/// The music as a companion: sleeve, words, shape and controls stay beside whatever is open.
fn studio(ui: &mut Ui, st: &mut State, dx: f32, cmd: &mut Vec<WinCmd>) {
    let w = studio_w(ui.w);
    let top = if cfg!(target_os = "macos") { 40.0 } else { 14.0 };
    let r = rect(14.0 + dx, top, w, ui.h - top - 14.0);
    let s = ui.skin;
    // Navigation runs along the top of the page side.
    let nx = r.r() + 26.0;
    let nav = rect(nx - 12.0, 8.0, ui.w - nx - if cfg!(windows) { 150.0 } else { 8.0 }, 44.0);
    ui.block(nav);
    ui.glass(nav, 22.0, 0.6, 0.0);
    tabs(ui, st, nx - 7.0, 30.0, nav.w - 60.0, false);
    me(ui, st, nav.r() - 24.0, 30.0, 30.0);
    ui.block(r);
    ui.glass(r, 26.0, 0.52, 0.0);
    logo(ui, st, r.x + 32.0, r.y + 32.0, 34.0);
    let Some(t) = st.now.and_then(|i| st.lib.get(i)).cloned() else { ui.text(r.x + 24.0, r.y + 80.0, "Nothing playing", HEAD, s.ink2); if ui.pill(id("st-shuf", 0), r.x + 22.0, r.y + 112.0, Some(Icon::Shuffle), "Shuffle everything", true).0 { st.toggle(); } return };
    if ui.icon_button(id("st-q", 0), Icon::Queue, r.r() - 30.0, r.y + 32.0, 18.0, st.panel) { st.panel = !st.panel; }
    let liked = st.liked(t.id);
    if ui.icon_button(id("st-like", 0), if liked { Icon::HeartOn } else { Icon::Heart }, r.r() - 66.0, r.y + 32.0, 18.0, false) { st.like(t.id); }
    let foot = 214.0;
    let d = (w - 44.0).min((r.h - 64.0 - foot - 60.0).max(120.0));
    let c = rect(r.cx() - d / 2.0, r.y + 64.0, d, d);
    let q = ui.button(id("st-open", 0), c);
    let k = if st.set.reduce_motion { 0.0 } else { st.listen.kick };
    ui.shadow(c, 16.0, 24.0, 10.0, 0.5);
    let m = ui.anim(id("hero-s", 0), st.hero_slot as f32, Spring { response: 1.1, damp: 1.0 }).clamp(0.0, 1.0);
    ui.hero(c.scale(1.0 + 0.010 * k), 14.0, (0.0, 0.0), m, 1.0);
    if q.clicked { st.open = true; }
    let mut y = c.b() + 16.0;
    ui.text_in(r.x + 22.0, y, w - 44.0, &t.title, style(Face::Title, 19.0), s.ink);
    ui.text_in(r.x + 22.0, y + 27.0, w - 44.0, &show_artists(&t.artist), BODY, s.ink2);
    y += 54.0;
    // What is left over goes to the words, or to the sound itself.
    let by = r.b() - foot + 48.0;
    let v = rect(r.x + 22.0, y, w - 44.0, by - y - 6.0);
    if v.h > 44.0 { match st.lyrics.clone().filter(|l| l.synced) {
        Some(l) => { let secs = st.clock().secs; if let Some(i) = l.at(secs + 0.1) { ui.push_clip(v, 10.0); let mut ly = v.y; for (n, x) in l.lines[i..].iter().filter(|x| !x.text.is_empty()).take(3).enumerate() { let z = ui.t.shape(&x.text, style(Face::Stage, 17.0).lead(1.2), Some(v.w)); let e = ui.anim(id("st-ly", (x.at * 100.0) as u64), if n == 0 && x.at <= secs + 0.1 { 1.0 } else { 0.0 }, GLIDE); ui.run(&z, v.x, ly, a(s.ink, 0.34 + 0.66 * e), 1.0); ly += z.h + 8.0; } ui.pop_clip(); } }
        None => ui.vis(0, v, 0.9),
    } }
    let n = st.clock();
    wave(ui, st, id("st-seek", 0), rect(r.x + 22.0, by, w - 44.0, 40.0), &t, n.secs, n.duration);
    ui.text(r.x + 22.0, by + 44.0, &clock(n.secs), MONO, s.ink2);
    ui.text_r(r.r() - 22.0, by + 44.0, &clock(n.duration), MONO, s.ink3);
    fmt_badge(ui, st, &t, r.cx(), by + 42.0, false);
    let cy = by + 100.0;
    if ui.icon_button(id("st-shufb", 0), Icon::Shuffle, r.cx() - 104.0, cy, 17.0, st.queue.shuffle) { st.set_shuffle(); }
    if ui.icon_button(id("st-prev", 0), Icon::Prev, r.cx() - 56.0, cy, 22.0, false) { st.prev(); }
    play_disc(ui, st, id("st-play", 0), r.cx(), cy, 50.0);
    if ui.icon_button(id("st-next", 0), Icon::Next, r.cx() + 56.0, cy, 22.0, false) { st.next(); }
    let rep = st.queue.repeat;
    if ui.icon_button(id("st-rep", 0), if rep == Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, r.cx() + 104.0, cy, 17.0, rep != Repeat::Off) { st.cycle_repeat(); }
    let vy = r.b() - 24.0;
    if ui.icon_button(id("st-mute", 0), if st.set.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, r.x + 34.0, vy, 17.0, false) { st.mute(); }
    volume(ui, st, id("st-vol", 0), rect(r.x + 58.0, vy - 8.0, w - 150.0, 16.0));
    if ui.icon_button(id("st-mini", 0), Icon::Mini, r.r() - 34.0, vy, 17.0, false) { cmd.push(WinCmd::Mini); }
    if ui.icon_button(id("st-sleep", 0), Icon::Moon, r.r() - 68.0, vy, 17.0, st.more.sleep.is_some()) { sleep_menu(ui, st); }
}

/// One small capsule that opens into navigation when you reach for it.
/// A pill that opens to hold everything. One spring drives it: the pointer is tested against the width it already has.
fn quiet(ui: &mut Ui, st: &mut State, dy: f32, cmd: &mut Vec<WinCmd>) {
    let s = ui.skin;
    let t = st.now.and_then(|i| st.lib.get(i)).cloned();
    let k = id("quiet", 0);
    const NAV_W: f32 = 270.0;
    const TOOLS_W: f32 = 178.0;
    let room = ui.w - 40.0;
    // Around the title: the sleeve, the transport and the ends.
    const FIXED: f32 = 242.0;
    let mut tw = t.as_ref().map(|t| ui.t.width(&t.title, HEAD).max(ui.t.width(&show_artists(&t.artist), BODY)).clamp(90.0, 230.0)).unwrap_or(0.0);
    // In a narrow window the title gives way first, then the volume and its neighbours.
    let tools = t.is_some() && FIXED + 90.0 + NAV_W + TOOLS_W <= room;
    let extra = NAV_W + if tools { TOOLS_W } else { 0.0 };
    if t.is_some() { tw = tw.min((room - FIXED - extra).max(60.0)); }
    let small = if t.is_some() { FIXED + tw } else { NAV_W + 22.0 };
    let big = if t.is_some() { small + extra } else { small };
    let was = match ui.anim_now(k) { v if v > 0.0 => v, _ => small };
    let zone = rect((ui.w - was) / 2.0, ui.h - 92.0 + dy, was, 66.0);
    let held = ui.inp.down && was > (small + big) / 2.0;
    let over = ui.hot(zone.pad(-8.0, -10.0, -8.0, -20.0)) || held || t.is_none();
    let w = ui.anim(k, if over { big } else { small }, NAV).clamp(small.min(big) - 6.0, big + 10.0);
    let r = rect((ui.w - w) / 2.0, zone.y, w, 66.0);
    ui.block(r);
    ui.glass(r, 33.0, 0.62, 0.0);
    let mut x = r.x + 8.0;
    if let Some(t) = &t {
        let c = rect(x, r.y + 8.0, 50.0, 50.0);
        let q = ui.button(id("q-open", 0), rect(c.x, r.y, 64.0 + tw, r.h));
        ui.art(art_key(t), c.scale(1.0 + 0.02 * st.listen.kick), 25.0, 1.0);
        let n = st.clock();
        ui.arc((c.cx(), c.cy()), 28.5, 0.0, (n.secs / n.duration.max(0.1)) as f32, 2.0, s.accent);
        if q.clicked { st.open = true; }
        ui.text_in(c.r() + 14.0, r.y + 14.0, tw + 4.0, &t.title, HEAD, s.ink);
        ui.text_in(c.r() + 14.0, r.y + 34.0, tw + 4.0, &show_artists(&t.artist), BODY, s.ink2);
        x = c.r() + tw + 46.0;
        if ui.icon_button(id("q-prev", 0), Icon::Prev, x, r.cy(), 18.0, false) { st.prev(); }
        play_disc(ui, st, id("q-play", 0), x + 44.0, r.cy(), 42.0);
        if ui.icon_button(id("q-next", 0), Icon::Next, x + 88.0, r.cy(), 18.0, false) { st.next(); }
        x += 126.0;
    }
    // Each control arrives as the edge of the pill passes it, and is only there to press once it is whole.
    let end = r.r() - 8.0;
    let old = ui.fade;
    let show = |ui: &mut Ui, right: f32| -> bool { let v = ((end - right) / 16.0 + 1.0).clamp(0.0, 1.0); ui.fade = old * v * v; v > 0.6 };
    if show(ui, x + 34.0) { logo(ui, st, x + 18.0, r.cy(), 30.0); }
    for (i, (ic, _)) in NAV_ITEMS.into_iter().enumerate().skip(1) {
        let cx = x + 20.0 + i as f32 * 38.0;
        if show(ui, cx + 14.0) && ui.icon_button(id("q-nav", i as u64), ic, cx, r.cy(), 18.0, nav_at(&st.view) == i) { nav_go(ui, st, i); }
    }
    if tools {
        let x = x + NAV_W + 4.0;
        if show(ui, x + 70.0) { volume(ui, st, id("q-vol", 0), rect(x, r.cy() - 8.0, 70.0, 16.0)); }
        if show(ui, x + 110.0) && ui.icon_button(id("q-queue", 0), Icon::Queue, x + 98.0, r.cy(), 18.0, st.panel) { st.panel = !st.panel; }
        if show(ui, x + 146.0) && ui.icon_button(id("q-mini", 0), Icon::Mini, x + 134.0, r.cy(), 18.0, false) { cmd.push(WinCmd::Mini); }
    }
    ui.fade = old;
}

fn dock_at(ui: &mut Ui, st: &mut State, left: f32, dy: f32, cmd: &mut Vec<WinCmd>) {
    if st.now.is_none() { return; }
    let e = ui.anim_from(id("dock", 0), 0.0, 1.0, GLIDE);
    let w = (ui.w - left - 20.0).min(1320.0);
    let r = rect(left + (ui.w - left - 20.0 - w) / 2.0, ui.h - 96.0 + dy + 60.0 * (1.0 - e), w, 80.0);
    ui.block(r);
    ui.glass(r, 24.0, 0.60, 0.0);
    dock(ui, st, r, cmd);
}

/// Volume with its number: the level floats above the handle while it moves.
pub fn volume(ui: &mut Ui, st: &mut State, k: Id, r: Rect) {
    if let Some(v) = ui.slider(k, r, st.set.volume) { st.volume(v); }
    let zone = r.pad(-30.0, -14.0, -8.0, -14.0);
    if ui.hot(zone) { let n = ui.inp.notch.1 * 0.02 + ui.inp.scroll.1 * 0.002; if n != 0.0 { let v = (st.set.volume + n).clamp(0.0, 1.0); st.volume(v); } }
    if (st.set.volume - st.more.vol_seen).abs() > 1e-4 { st.more.vol_seen = st.set.volume; if !st.more.shots { st.more.vol_at = ui.time; } }
    let on = ui.hot(zone) || ui.time - st.more.vol_at < 1.1;
    if on { ui.moving = true; }
    let h = ui.anim(k ^ 0x51, on as u8 as f32, SNAP).clamp(0.0, 1.0);
    if h < 0.01 { return; }
    let s = ui.skin;
    let v = st.set.volume;
    let db = if v <= 0.001 { "silent".to_string() } else if v >= 0.999 { "0 dB".into() } else { format!("{:.1} dB", 20.0 * taper(v).log10()) };
    let x = ui.anim(k ^ 0x52, r.x + r.w * v, SNAP);
    let b = rect(x - 35.0, r.y - 56.0 + 8.0 * (1.0 - h), 70.0, 46.0);
    let old = ui.fade; ui.fade *= h;
    ui.fill(b, 13.0, a(s.raised, 0.98)); ui.outline(b, 13.0, a(s.ink, 0.12), 1.0);
    ui.text_c(b.cx(), b.y + 4.0, &format!("{:.0}", v * 100.0), style(Face::Title, 18.0), s.ink);
    ui.text_c(b.cx(), b.y + 27.0, &db, style(Face::Mono, 9.5), s.ink3);
    ui.fade = old;
}

/// Format above, verdict below, on one centre line. Resting on the pill opens the audio card.
pub fn fmt_badge(ui: &mut Ui, st: &mut State, t: &Track, cx: f32, y: f32, text: bool) {
    let c = ui.skin.ink2;
    let mut y = y;
    if text { ui.text_c(cx, y, &t.format(), MONO, c); y += 20.0; }
    let k = id("badge", (cx as u64) << 8 ^ text as u64);
    if let Some(r) = verdict(ui, st, k, cx, y) {
        let hot = ui.hot(rect(r.x, if text { y - 20.0 } else { r.y }, r.w, r.b() - if text { y - 20.0 } else { r.y }));
        let h = ui.anim(k ^ 1, hot as u8 as f32, SNAP).clamp(0.0, 1.0);
        if h > 0.01 { st.more.card = Some((r, h * ui.fade)); }
    }
}

/// Exactly what happens to this track on its way out.
fn info_card(ui: &mut Ui, st: &mut State) {
    let Some((at, h)) = st.more.card else { return };
    let (Some(t), Some(p)) = (st.now.and_then(|i| st.lib.get(i)).cloned(), st.status.path.clone()) else { return };
    let s = ui.skin;
    let an = st.waves.get(&t.id).cloned();
    let rows = facts(&t, &p, an.as_deref());
    let ch = if p.changes.is_empty() { vec!["Every sample arrives as it was recorded".to_string()] } else { p.changes.clone() };
    let (w, hh) = (330.0, 92.0 + rows.len() as f32 * 21.0 + ch.len() as f32 * 19.0);
    let y = if at.y - hh - 34.0 > 10.0 { at.y - hh - 32.0 + 8.0 * (1.0 - h) } else { at.b() + 12.0 - 8.0 * (1.0 - h) };
    let r = rect((at.cx() - w / 2.0).clamp(12.0, ui.w - w - 12.0), y, w, hh);
    ui.fade = h;
    ui.glass(r, 18.0, 0.92, 0.0);
    let (c, l) = verdict_of(ui, &p);
    ui.text(r.x + 20.0, r.y + 15.0, l, style(Face::Title, 17.0), c);
    let mut y = r.y + 46.0;
    for (k, v) in &rows { ui.text(r.x + 20.0, y, k, style(Face::Text, 12.0), s.ink3); let z = ui.t.fit(v, style(Face::Medium, 12.0), w - 140.0); ui.run(&z, r.r() - 20.0 - z.w, y, s.ink, 1.0); y += 21.0; }
    ui.fill(rect(r.x + 20.0, y + 6.0, w - 40.0, 1.0), 0.0, a(s.ink, 0.10));
    y += 16.0;
    for x in &ch { ui.fill(rect(r.x + 21.0, y + 6.0, 5.0, 5.0), 2.5, c); ui.text_in(r.x + 34.0, y, w - 54.0, x, style(Face::Text, 12.0), s.ink2); y += 19.0; }
    ui.fade = 1.0;
}
pub fn verdict_of(ui: &Ui, p: &ao_engine::SignalPath) -> ([f32; 4], &'static str) { let s = ui.skin; match p.verdict { ao_engine::Verdict::BitPerfect => (s.good, "Bit-perfect"), ao_engine::Verdict::Untouched => (s.eligible, "Untouched by AO"), ao_engine::Verdict::Processed => (s.warn, "Processed") } }
pub fn facts(t: &Track, p: &ao_engine::SignalPath, an: Option<&ao_library::analyze::Analysis>) -> Vec<(&'static str, String)> {
    use ao_engine::signal::khz;
    let (i, o) = (&p.source, &p.output);
    let mut v = vec![("Source", if i.lossy { i.codec.clone() } else if let Some(d) = i.dsd_rate { format!("{} {}", i.codec, khz(d)) } else { format!("{} {}-bit {}", i.codec, i.bits, khz(i.rate)) }), ("Channels", match i.channels { 1 => "Mono".into(), 2 => "Stereo".into(), n => format!("{n}") })];
    if t.bitrate > 0 { v.push(("Bitrate", format!("{} kbps", t.bitrate))); }
    v.push(("Output", o.device.clone()));
    v.push(("Sent as", format!("{}-bit {}, {}", o.bits, khz(o.rate), match o.mode { ao_engine::OutputMode::Exclusive => "exclusive", ao_engine::OutputMode::MatchRate => "matched", _ => "shared" })));
    if o.latency_frames > 0 { v.push(("Device delay", format!("{:.0} ms", o.latency_frames as f32 / o.rate.max(1) as f32 * 1000.0))); }
    if let Some(l) = an.and_then(|a| a.lufs) { v.push(("Loudness", format!("{l:.1} LUFS"))); }
    if let Some(a) = an.filter(|a| a.peak > 0.0) { v.push(("True peak", format!("{:+.1} dBTP", 20.0 * a.peak.log10()))); }
    v
}

pub fn sleep_menu(ui: &mut Ui, st: &mut State) { let sel = match st.more.sleep { None => 0, Some(Sleep::Track) => 6, Some(Sleep::At(_, m)) => [15, 30, 45, 60, 90].iter().position(|x| *x == m).unwrap_or(0) + 1 }; st.menu = Some(Menu::Pick { what: Pick::Sleep, at: ui.inp.mouse, items: SLEEP.iter().map(|s| s.to_string()).collect(), sel: Some(sel) }); }

fn dock(ui: &mut Ui, st: &mut State, r: Rect, cmd: &mut Vec<WinCmd>) {
    let Some(t) = st.now.and_then(|i| st.lib.get(i)).cloned() else { return };
    let s = ui.skin;
    let n = st.clock();
    // Sleeve and titles open the full player.
    let c = rect(r.x + 12.0, r.y + 12.0, 56.0, 56.0);
    let tw = (r.w * 0.21).clamp(130.0, 230.0);
    let q = ui.button(id("dock-open", 0), rect(r.x, r.y, 80.0 + tw, r.h));
    let h = ui.on(id("dock-open", 1), q.hover);
    let b = c.scale(1.0 + 0.035 * h + 0.02 * st.listen.kick * !st.set.reduce_motion as u8 as f32);
    ui.shadow(b, 11.0, 12.0, 4.0, 0.4);
    ui.art(art_key(&t), b, 11.0, 1.0);
    if h > 0.01 { ui.fill(b, 11.0, [0.0, 0.0, 0.0, 0.45 * h]); ui.icon(Icon::Expand, b.cx(), b.cy(), 20.0, [1.0, 1.0, 1.0, h]); }
    if q.clicked { st.open = true; }
    ui.text_in(c.r() + 14.0, r.y + 20.0, tw, &t.title, HEAD, s.ink);
    ui.text_in(c.r() + 14.0, r.y + 40.5, tw, &show_artists(&t.artist), BODY, s.ink2);
    // Transport
    let mut x = c.r() + 14.0 + tw + 26.0;
    if ui.icon_button(id("prev", 0), Icon::Prev, x, r.cy(), 20.0, false) { st.prev(); }
    play_disc(ui, st, id("play", 0), x + 46.0, r.cy(), 44.0);
    if ui.icon_button(id("next", 0), Icon::Next, x + 92.0, r.cy(), 20.0, false) { st.next(); }
    x += 128.0;
    // Right cluster
    let mut rx = r.r() - 30.0;
    if ui.icon_button(id("q", 0), Icon::Queue, rx, r.cy(), 19.0, st.panel) { st.panel = !st.panel; }
    rx -= 36.0;
    if ui.icon_button(id("mini", 0), Icon::Mini, rx, r.cy(), 18.0, false) { cmd.push(WinCmd::Mini); }
    rx -= 36.0;
    if r.w > 900.0 { if ui.icon_button(id("sleep", 0), Icon::Moon, rx, r.cy(), 18.0, st.more.sleep.is_some()) { sleep_menu(ui, st); } rx -= 36.0; }
    let liked = st.liked(t.id);
    if ui.icon_button(id("like", 0), if liked { Icon::HeartOn } else { Icon::Heart }, rx, r.cy(), 19.0, false) { st.like(t.id); }
    rx -= 26.0;
    if r.w > 760.0 {
        let vw = 78.0;
        volume(ui, st, id("vol", 0), rect(rx - vw, r.cy() - 8.0, vw, 16.0));
        rx -= vw + 20.0;
        if ui.icon_button(id("mute", 0), if st.set.volume <= 0.0 { Icon::Mute } else { Icon::Volume }, rx, r.cy(), 19.0, false) { st.mute(); }
        rx -= 26.0;
    }
    let wide = rx - x > 330.0;
    if wide { fmt_badge(ui, st, &t, rx - 52.0, r.y + 19.0, true); rx -= 122.0; }
    let ww = rx - x;
    if ww > 60.0 {
        ui.text(x, r.cy() - 7.6, &clock(n.secs), MONO, s.ink2);
        ui.text_r(rx, r.cy() - 7.6, &clock(n.duration), MONO, s.ink3);
        wave(ui, st, id("seek", 0), rect(x + 46.0, r.y + 21.0, ww - 92.0, 38.0), &t, n.secs, n.duration);
    }
}

fn queue_panel(ui: &mut Ui, st: &mut State, np: f32) {
    let p = ui.anim(id("panel", 0), st.panel as u8 as f32, GLIDE).clamp(0.0, 1.0);
    if p < 0.004 { return; }
    let w = 356.0;
    let foot = (ui.foot - 34.0).max(0.0);
    let r = rect(ui.w - (w + 14.0) * p, 60.0, w, ui.h - 60.0 - 14.0 - foot * (1.0 - np));
    ui.fade = p;
    ui.block(r);
    ui.glass(r, 22.0, 0.72, 0.0);
    let s = ui.skin;
    ui.text(r.x + 22.0, r.y + 20.0, "Up next", TITLE, s.ink);
    if ui.icon_button(id("q-close", 0), Icon::Close, r.r() - 30.0, r.y + 34.0, 16.0, false) { st.panel = false; }
    let rep = st.queue.repeat;
    if ui.icon_button(id("q-rep", 0), if rep == Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, r.r() - 66.0, r.y + 34.0, 17.0, rep != Repeat::Off) { st.cycle_repeat(); }
    if ui.icon_button(id("q-shuf", 0), Icon::Shuffle, r.r() - 102.0, r.y + 34.0, 17.0, st.queue.shuffle) { st.set_shuffle(); }
    let left: f64 = st.queue.items.iter().skip(st.queue.at).filter_map(|e| st.lib.get(e.id)).map(|t| t.secs).sum();
    ui.text(r.x + 22.0, r.y + 50.0, &format!("{} tracks, {}", st.queue.items.len() - st.queue.at.min(st.queue.items.len()), span(left)), BODY, s.ink3);
    let v = r.pad(10.0, 78.0, 10.0, 10.0);
    ui.push_clip(v, 14.0);
    let items = st.queue.items.clone();
    let o = ui.scroll(id("q-scroll", 0), v, items.len() as f32 * 50.0 + 16.0);
    let lib = st.lib.clone();
    let mut act = None;
    let first = ((o / 50.0) as usize).min(items.len());
    for (i, e) in items.iter().enumerate().skip(first).take((v.h / 50.0) as usize + 2) {
        let Some(t) = lib.get(e.id) else { continue };
        let k = id("qi", e.token);
        // Rows glide to their new place when the order changes.
        let y = v.y + 8.0 - o + ui.anim(k, i as f32 * 50.0, NAV);
        let b = rect(v.x, y, v.w, 48.0);
        let q = ui.button(k ^ 1, b);
        let h = ui.on(k ^ 2, ui.hot(b));
        let cur = i == st.queue.at;
        let dim = if i < st.queue.at { 0.45 } else { 1.0 };
        ui.fill(b, 11.0, a(s.ink, 0.07 * h + if cur { 0.07 } else { 0.0 }));
        let c = rect(b.x + 6.0, b.y + 6.0, 36.0, 36.0);
        ui.art(art_key(t), c, 6.0, dim);
        if cur { ui.fill(c, 6.0, [0.0, 0.0, 0.0, 0.55]); bars(ui, st, c.cx(), c.cy(), 13.0); }
        let tw = b.w - 104.0;
        ui.text_in(b.x + 52.0, b.y + 6.0, tw, &t.title, style(Face::Semi, 13.0), a(if cur { s.accent } else { s.ink }, dim));
        ui.text_in(b.x + 52.0, b.y + 24.5, tw, &show_artists(&t.artist), style(Face::Text, 12.0), a(s.ink2, dim));
        if h > 0.3 && !cur { let z = ui.button(k ^ 3, rect(b.r() - 38.0, b.y, 38.0, b.h)); ui.icon(Icon::Close, b.r() - 20.0, b.cy(), 14.0, if z.hover { s.ink } else { s.ink3 }); if z.clicked { act = Some((i, true)); continue; } }
        else { ui.text_r(b.r() - 10.0, b.cy() - 7.6, &clock(t.secs), MONO, a(s.ink3, dim)); }
        if q.clicked && !cur { act = Some((i, false)); }
    }
    ui.pop_clip();
    match act { Some((i, true)) => { st.queue.remove(i); st.send_next(); st.save_soon(); } Some((i, false)) => st.jump(i), None => {} }
    ui.fade = 1.0;
}

fn menu(ui: &mut Ui, st: &mut State, cmd: &mut Vec<WinCmd>) {
    let Some(m) = st.menu.clone() else { return };
    let lib = st.lib.clone();
    let (tid, at, mut items): (TrackId, (f32, f32), Vec<(Icon, String, u32)>) = match &m {
        Menu::Track { id, at, list } => {
            let mut v = vec![(Icon::Next, "Play next".to_string(), 0u32), (Icon::Queue, "Add to queue".into(), 1), (if st.liked(*id) { Icon::HeartOn } else { Icon::Heart }, if st.liked(*id) { "Remove from favourites" } else { "Add to favourites" }.into(), 2),
                (Icon::Plus, "Add to playlist…".into(), 3), (Icon::Disc, "Go to album".into(), 4), (Icon::Listen, "Go to artist".into(), 5), (Icon::Folder, if cfg!(windows) { "Show in Explorer" } else { "Show in Finder" }.into(), 6)];
            if lib.get(*id).is_some_and(|t| t.path.starts_with("ao:net")) {
                if st.more.here.contains(id) { v.push((Icon::Trash, "Remove download".into(), 9)); } else { let l = v.len() - 1; v[l] = (Icon::Save, "Download".into(), 8); }
            }
            if list.is_some() { v.push((Icon::Trash, "Remove from playlist".into(), 7)); }
            (*id, *at, v)
        }
        Menu::Pick { at, items, sel, .. } => (0, *at, items.iter().enumerate().map(|(i, l)| (if *sel == Some(i) { Icon::Check } else { Icon::Blank }, l.clone(), i as u32)).collect()),
        Menu::Lists { id, at } => (*id, *at, st.user.playlists.iter().take(12).enumerate().map(|(i, p)| (Icon::Library, p.name.clone(), 100 + i as u32)).chain([(Icon::Plus, "New playlist".into(), 99)]).collect()),
    };
    let s = ui.skin;
    let e = ui.anim_from(id("menu", (at.0 * 7.0) as u64 ^ items.len() as u64), 0.0, 1.0, SNAP).clamp(0.0, 1.0);
    let stars = matches!(m, Menu::Track { .. });
    let (w, h) = (226.0, items.len() as f32 * 36.0 + 12.0 + if stars { 40.0 } else { 0.0 });
    let r = rect(at.0.min(ui.w - w - 12.0), at.1.min(ui.h - h - 12.0).max(12.0) + 8.0 * (1.0 - e), w, h);
    ui.block(rect(0.0, 0.0, ui.w, ui.h));
    ui.fade = e;
    ui.glass(r, 15.0, 0.84, 0.0);
    let mut pick = None;
    if stars { rating(ui, st, id("mstar", 0), r.x + 24.0, r.b() - 26.0, tid, 18.0); }
    for (i, (ic, l, c)) in items.drain(..).enumerate() {
        let b = rect(r.x + 6.0, r.y + 6.0 + i as f32 * 36.0, w - 12.0, 36.0);
        let q = ui.button(id("mi", i as u64), b);
        let h = ui.on(id("mih", i as u64), q.hover);
        ui.fill(b, 10.0, a(s.ink, 0.09 * h));
        ui.icon(ic, b.x + 20.0, b.cy(), 16.0, mix(s.ink2, s.ink, h));
        ui.text_in(b.x + 40.0, b.y + 9.0, w - 64.0, &l, style(Face::Medium, 13.0), s.ink);
        if q.clicked { pick = Some(c); }
    }
    ui.fade = 1.0;
    let outside = ui.inp.pressed && !r.has(ui.inp.mouse);
    if ui.inp.pressed { ui.claimed = true; }
    let Some(c) = pick else { if outside { st.menu = None; } return };
    st.menu = None;
    if let Menu::Pick { what, .. } = m { st.chosen(what, c as usize); return; }
    match c {
        0 => { st.queue.play_next(tid); st.send_next(); st.toast("Plays next", false); }
        1 => { st.queue.add(tid); st.send_next(); st.toast("Added to the queue", false); }
        2 => st.like(tid),
        3 => st.menu = Some(Menu::Lists { id: tid, at }),
        4 => if let Some(i) = lib.album_of.get(&tid) { st.go(View::Album(lib.albums[*i].key)); },
        5 => if let Some(k) = lib.lead.get(&tid) { st.go(View::Artist(*k)); },
        6 => cmd.push(WinCmd::Reveal(tid)),
        7 => if let Menu::Track { list: Some(l), .. } = m { if let Some(p) = st.user.playlists.iter_mut().find(|p| p.id == l) { p.tracks.retain(|x| *x != tid); st.save_soon(); } },
        8 => st.download(&[tid]),
        9 => st.dl_remove(tid),
        99 => { let n = st.new_playlist(Some(tid)); st.toast(format!("Created Playlist {n}"), false); }
        n => if let Some(p) = st.user.playlists.get_mut(n as usize - 100) { let name = p.name.clone(); if !p.tracks.contains(&tid) { p.tracks.push(tid); } st.save_soon(); st.toast(format!("Added to {name}"), false); },
    }
}

/// Five stars in half steps. Pressing the same rating again clears it.
pub fn rating(ui: &mut Ui, st: &mut State, k: Id, x: f32, cy: f32, t: TrackId, d: f32) {
    let r = rect(x - 4.0, cy - d, d * 1.5 * 5.0 + 8.0, d * 2.0);
    let q = ui.button(k, r);
    let have = st.user.ratings.get(&t).copied().unwrap_or(0);
    let at = ((((ui.inp.mouse.0 - x) / (d * 1.5) * 2.0).floor() as i32 + 1).clamp(1, 10)) as u8;
    let show = if q.hover { at } else { have };
    let s = ui.skin;
    for i in 0..5u8 {
        let cx = x + d * 0.5 + i as f32 * d * 1.5;
        ui.icon(Icon::Star, cx, cy, d, a(s.ink, 0.35));
        let f = (show as f32 / 2.0 - i as f32).clamp(0.0, 1.0);
        if f > 0.0 { ui.push_clip(rect(cx - d / 2.0, cy - d / 2.0, d * f, d), 0.0); ui.icon(Icon::StarOn, cx, cy, d, s.accent); ui.pop_clip(); }
    }
    if q.clicked { st.rate(t, at); }
}

/// Who is listening.
fn people(ui: &mut Ui, st: &mut State, cmd: &mut Vec<WinCmd>) {
    let e = ui.anim(id("people", 0), st.more.who as u8 as f32, NAV).clamp(0.0, 1.0);
    if e < 0.01 { return; }
    let s = ui.skin;
    ui.block(rect(0.0, 0.0, ui.w, ui.h));
    ui.fade = e;
    ui.fill(rect(0.0, 0.0, ui.w, ui.h), 0.0, [0.0, 0.0, 0.0, 0.45]);
    let n = st.more.profiles.list.len();
    let (w, h) = (560.0f32.min(ui.w - 40.0), 430.0);
    let r = rect((ui.w - w) / 2.0, (ui.h - h) / 2.0 + 14.0 * (1.0 - e), w, h);
    ui.glass(r, 26.0, 0.95, 0.0);
    ui.text(r.x + 28.0, r.y + 22.0, "Who’s listening", TITLE, s.ink);
    if ui.icon_button(id("pp-x", 0), Icon::Close, r.r() - 34.0, r.y + 36.0, 16.0, false) { st.more.who = false; }
    let step = ((w - 56.0) / (n + 1) as f32).min(92.0);
    let mut go = None;
    for (i, p) in st.more.profiles.list.clone().iter().enumerate() {
        let c = rect(r.x + 28.0 + i as f32 * step, r.y + 70.0, 60.0, 60.0);
        let q = ui.button(id("pp", p.id), rect(c.x, c.y, 60.0, 88.0));
        face(ui, p, c.scale(if q.hover { 1.04 } else { 1.0 }));
        let on = p.id == st.more.profiles.current;
        if on { ui.outline(c.scale(1.14), 40.0, s.accent, 2.0); }
        let z = ui.t.fit(if p.name.is_empty() { "You" } else { &p.name }, style(Face::Medium, 12.5), step - 6.0);
        ui.run(&z, c.cx() - z.w / 2.0, c.b() + 12.0, if on { s.ink } else { s.ink2 }, 1.0);
        if q.clicked && !on { go = Some(p.id); }
    }
    let c = rect(r.x + 28.0 + n as f32 * step, r.y + 70.0, 60.0, 60.0);
    if n < 8 { let q = ui.button(id("pp-add", 0), c); ui.outline(c, 30.0, a(s.ink, if q.hover { 0.5 } else { 0.2 }), 1.5); ui.icon(Icon::Plus, c.cx(), c.cy(), 20.0, s.ink2); ui.text_c(c.cx(), c.b() + 12.0, "Add", style(Face::Medium, 12.5), s.ink2); if q.clicked { let n = format!("Listener {}", n + 1); st.add_profile(&n); st.more.who = true; ui.focus = Some(id("pp-name", 0)); return; } }
    let y = r.y + 182.0;
    ui.fill(rect(r.x + 28.0, y, w - 56.0, 1.0), 0.0, a(s.ink, 0.08));
    let mut name = st.more.profiles.me().name.clone();
    if ui.field(id("pp-name", 0), rect(r.x + 28.0, y + 18.0, 250.0, 40.0), &mut name, "Your name", None) { st.more.profiles.me_mut().name = name.chars().take(28).collect(); st.more.profiles.save(); }
    if ui.pill(id("pp-pic", 0), r.x + 290.0, y + 19.0, Some(Icon::Plus), "Use a picture", false).0 { cmd.push(WinCmd::Avatar); }
    // Letters, then drawings, all in the listener's own colour.
    let cur = st.more.profiles.me().clone();
    for i in 0..12u8 {
        let mut p = cur.clone(); p.kind = i / 6; p.style = i % 6;
        let c = rect(r.x + 28.0 + i as f32 * 41.0, y + 78.0, 34.0, 34.0);
        let q = ui.button(id("pp-st", i as u64), c);
        face(ui, &p, c.scale(if q.hover { 1.08 } else { 1.0 }));
        if cur.kind == p.kind && cur.style == p.style { ui.outline(c.scale(1.2), 21.0, s.accent, 1.6); }
        if q.clicked { let m = st.more.profiles.me_mut(); m.kind = p.kind; m.style = p.style; st.more.profiles.save(); }
    }
    let hr = rect(r.x + 28.0, y + 134.0, w - 56.0, 12.0);
    for i in 0..60 { let c = ao_library::art::from_hsl(i as f32 / 60.0, 0.72, 0.55); ui.fill(rect(hr.x + hr.w * i as f32 / 60.0, hr.y + 3.0, hr.w / 60.0 + 0.5, 6.0), 0.0, [c[0], c[1], c[2], 1.0]); }
    if let Some(v) = ui.slider(id("pp-hue", 0), hr, cur.hue) { st.more.profiles.me_mut().hue = v; st.more.profiles.save(); }
    ui.text_in(r.x + 28.0, y + 164.0, w - 56.0, "Each listener has their own library view, playlists, sound, looks and history.", BODY, s.ink3);
    if cur.id != 0 { let ask = st.more.name == "\0drop"; if ui.pill(id("pp-del", 0), r.x + 28.0, y + 194.0, Some(Icon::Trash), if ask { "Press again to remove everything this profile kept" } else { "Remove this profile" }, false).0 { if ask { st.drop_profile(cur.id); } else { st.more.name = "\0drop".into(); } } }
    if let Some(i) = go { st.switch_profile(i); }
    if ui.inp.pressed && !r.has(ui.inp.mouse) { st.more.who = false; }
    if ui.inp.pressed { ui.claimed = true; }
    ui.fade = 1.0;
}

fn toasts(ui: &mut Ui, st: &State) {
    let s = ui.skin;
    // Just above the player, where the eye already is and no page title sits.
    let (top, step) = if st.open { (60.0, 50.0) } else { (ui.h - ui.foot - 14.0, -50.0) };
    let mid = ui.w / 2.0 + if st.open { 0.0 } else { match st.set.layout { 0 => 38.0, 3 => studio_w(ui.w) / 2.0, _ => 0.0 } };
    for (i, t) in st.toasts.iter().enumerate() {
        let k = id("toast", ao_library::hash(&t.text));
        let e = ui.anim_from(k, 0.0, (t.at.elapsed().as_secs_f32() < 4.1) as u8 as f32, NAV).clamp(0.0, 1.0);
        let y = ui.anim(k ^ 1, top + i as f32 * step, NAV);
        let st2 = style(Face::Medium, 13.0);
        let w = ui.t.width(&t.text, st2).min(ui.w - 200.0) + 48.0;
        let r = rect(mid - w / 2.0, y - 16.0 * (1.0 - e) * step.signum(), w, 42.0);
        ui.fade = e;
        ui.glass(r, 21.0, 0.84, 0.0);
        ui.fill(rect(r.x + 17.0, r.cy() - 3.5, 7.0, 7.0), 3.5, if t.bad { s.warn } else { s.accent });
        ui.text_in(r.x + 32.0, r.y + 12.0, ui.w - 200.0, &t.text, st2, s.ink);
        ui.moving = true;
    }
    ui.fade = 1.0;
}

/// Window buttons for Windows, where AO draws its own frame.
fn caption(ui: &mut Ui, cmd: &mut Vec<WinCmd>, np: f32) {
    let s = ui.skin;
    let ink = mix(s.ink, [0.96, 0.95, 0.94, 1.0], np);
    for (i, (ic, c)) in [(Icon::Close, WinCmd::Close), (Icon::Max, WinCmd::Max), (Icon::Min, WinCmd::Min)].into_iter().enumerate() {
        let r = rect(ui.w - 46.0 * (i as f32 + 1.0), 0.0, 46.0, 34.0);
        let q = ui.touch(id("cap", i as u64), r);
        let h = ui.on(id("caph", i as u64), q.hover);
        ui.fill(r, 0.0, if i == 0 { [0.77, 0.17, 0.11, h] } else { a(ink, 0.10 * h) });
        ui.icon(ic, r.cx(), r.cy(), 15.0, a(ink, 0.65 + 0.35 * h));
        if q.clicked { cmd.push(c); }
    }
}
