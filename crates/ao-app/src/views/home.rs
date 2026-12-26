//! The listener's own front page, their listening record, and the portrait of their library.
use super::{browse::*, shell::{face, WinCmd}, *};
use crate::more::{Pick, COUNTRIES, HOME};
use ao_library::Album;
use std::{cmp::Reverse, rc::Rc};

/// Sections in the listener's order, with anything new appended.
fn order(st: &State) -> Vec<(String, bool)> {
    let mut v: Vec<(String, bool)> = st.set.home.iter().filter(|x| HOME.iter().any(|h| h.0 == x.0)).cloned().collect();
    for h in HOME { if !v.iter().any(|x| x.0 == h.0) { v.push((h.0.into(), true)); } }
    v
}

pub fn home(ui: &mut Ui, st: &mut State, r: Rect, dy: f32, cmd: &mut Vec<WinCmd>) {
    let lib = st.lib.clone();
    if lib.tracks.is_empty() { empty(ui, st, r, cmd); return; }
    let s = ui.skin;
    let hk = id("home-h", 0);
    let content = ui.scroll_end(hk).max(1400.0);
    let o = begin(ui, st, r, content);
    let mut y = TOP + dy - o;
    let (hi, sub) = st.greeting();
    let up = hi.to_uppercase();
    let mut size = 66.0;
    while size > 30.0 && ui.t.width(&up, style(Face::Condensed, size)) > r.w - 170.0 { size -= 2.0; }
    ui.text(r.x - 1.0, y - 8.0, &up, style(Face::Condensed, size).lead(1.0), ui.head);
    ui.text_in(r.x + 1.0, y + size - 2.0, r.w - 180.0, &sub, style(Face::Text, 15.0), s.ink2);
    if ui.icon_button(id("home-edit", 0), Icon::Sort, r.r() - 16.0, y + 24.0, 18.0, st.more.edit_home) { st.more.edit_home = !st.more.edit_home; }
    if st.more.profiles.me().name.is_empty() { let w = ui.t.width("Add your name", style(Face::Semi, 13.0)) + 58.0; if ui.pill(id("home-name", 0), r.r() - 46.0 - w, y + 5.0, Some(Icon::Person), "Add your name", false).0 { st.more.who = true; ui.focus = Some(id("pp-name", 0)); } }
    y += size + 44.0;
    for (k, on) in order(st) {
        if !on { continue; }
        y += match k.as_str() {
            "feature" => feature(ui, st, r, y),
            "mixes" => mixes(ui, st, r, y),
            "week" => week(ui, st, r, y),
            "recent" => { let v = pick(&lib, st.user.recent.iter().copied(), 16); if v.len() > 2 { shelf(ui, st, r, y, "Played lately", &v) } else { 0.0 } }
            "graph" => { if lib.artists.len() < 5 { 0.0 } else { ui.text(r.x, y, "Library portrait", TITLE, s.ink); ui.text(r.x, y + 32.0, "Artists drawn together by the songs and genres they share", BODY, s.ink3); map(ui, st, rect(r.x, y + 58.0, r.w, 380.0), 42, "home"); 480.0 } }
            "charts" => charts(ui, st, r, y),
            "hires" => { let mut v: Vec<&Track> = lib.tracks.iter().filter(|t| t.hires()).collect(); v.sort_by_key(|t| Reverse((t.dsd, t.rate, t.bits))); let v = pick(&lib, v.iter().map(|t| t.id), 24); shelf(ui, st, r, y, "Highest resolution", &v) }
            "new" => { let mut v: Vec<&Album> = lib.albums.iter().collect(); v.sort_by_key(|x| (Reverse(x.added / 86400), Reverse(x.year))); let v: Vec<Album> = v.into_iter().take(24).cloned().collect(); shelf(ui, st, r, y, "New arrivals", &v) }
            _ => { let v = pick(&lib, st.user.favourites.iter().copied(), 24); shelf(ui, st, r, y, "Favourites", &v) }
        };
    }
    ui.scroll(hk, rect(0.0, 0.0, 0.0, 0.0), y + o - dy + ui.foot);
    ui.pop_clip();
}

/// Whatever is, or was last, on the deck.
fn feature(ui: &mut Ui, st: &mut State, r: Rect, y: f32) -> f32 {
    let lib = st.lib.clone();
    let s = ui.skin;
    let Some(t) = st.now.and_then(|i| lib.get(i)).or_else(|| lib.tracks.iter().max_by_key(|t| (t.rate, t.bits, t.id))).cloned() else { return 0.0 };
    let live = st.now.is_some();
    let d = (r.w * 0.27).clamp(196.0, 310.0);
    let c = rect(r.x, y + 6.0, d, d);
    if !ui.visible(rect(c.x, c.y, r.w, d + 40.0)) { return d + 58.0; }
    let q = ui.button(id("feature", 0), c);
    let lean = tilt(ui, c, st.set.reduce_motion);
    let g = if st.set.reduce_motion { 0.0 } else { st.listen.kick };
    ui.shadow(c, 16.0, 34.0, 18.0, 0.55);
    if live { let m = ui.anim(id("hero", 0), st.hero_slot as f32, Spring { response: 1.1, damp: 1.0 }).clamp(0.0, 1.0); ui.hero(c.scale(1.0 + 0.012 * g), 16.0, lean, m, 1.0); } else { ui.art(art_key(&t), c, 16.0, 1.0); }
    if q.clicked { if live { st.open = true; } else { st.play(&[t.id], 0); } }
    let x = c.r() + 40.0;
    let tw = r.r() - x;
    section(ui, x, c.y + 4.0, if st.playing() { "Now playing" } else if live { "Pick up where you left off" } else { "From your library" });
    // The title takes the largest size that fits in two lines.
    let up = t.title.to_uppercase();
    let mut size = 64.0;
    let run = loop { let z = ui.t.shape(&up, style(Face::Expanded, size).lead(1.02), Some(tw)); let long = up.split_whitespace().map(|w| ui.t.width(w, style(Face::Expanded, size))).fold(0.0, f32::max); if (z.lines <= 2 && z.h <= d - 142.0 && long <= tw) || size <= 22.0 { break z; } size -= 3.0; };
    let ty = c.y + 28.0;
    ui.push_clip(rect(x - 4.0, ty - 8.0, tw + 8.0, (d - 118.0).max(60.0)), 0.0);
    ui.run(&run, x, ty, s.ink, 1.0);
    ui.pop_clip();
    let my = ty + run.h.min(d - 130.0) + 10.0;
    ui.text_in(x, my, tw, &show_artists(&t.artist), style(Face::Medium, 17.0), s.ink2);
    ui.text_in(x, my + 29.0, tw, &format!("{}   {}", t.format(), clock(t.secs)), MONO, s.ink3);
    let by = c.b() - 40.0;
    let (hit, w1) = ui.pill(id("f-play", 0), x, by, Some(if st.playing() { Icon::Pause } else { Icon::Play }), if st.playing() { "Pause" } else { "Play" }, true);
    if hit { if live { st.toggle(); } else { st.play(&[t.id], 0); } }
    let (hit, _) = ui.pill(id("f-shuf", 0), x + w1 + 10.0, by, Some(Icon::Shuffle), "Shuffle everything", false);
    if hit { let ids: Vec<_> = lib.tracks.iter().map(|t| t.id).collect(); st.shuffle_all(&ids); }
    d + 58.0
}

/// Four covers as one square.
pub fn collage(ui: &mut Ui, st: &State, r: Rect, ids: &[TrackId], rad: f32) {
    let mut v: Vec<u64> = vec![];
    for i in ids { if let Some(t) = st.lib.get(*i) { let k = art_key(t); if !v.contains(&k) { v.push(k); if v.len() == 4 { break; } } } }
    if v.len() < 4 { ui.art(v.first().copied().unwrap_or(ao_library::art::GENERATED | 7), r, rad, 1.0); return; }
    let h = (r.w - 2.0) / 2.0;
    for (i, k) in v.iter().enumerate() { ui.art(*k, rect(r.x + (i % 2) as f32 * (h + 2.0), r.y + (i / 2) as f32 * (h + 2.0), h, h), rad * 0.5, 1.0); }
}

fn mixes(ui: &mut Ui, st: &mut State, r: Rect, y: f32) -> f32 {
    let m = st.mixes();
    if m.is_empty() { return 0.0; }
    let s = ui.skin;
    ui.text(r.x, y, "Made for you", TITLE, s.ink);
    let (w, h, gap) = (312.0, 124.0, 16.0);
    let v = rect(r.x - 14.0, y + 36.0, r.w + 28.0, h + 34.0);
    let o = ui.scroll_x(id("mixes", 0), v, m.len() as f32 * (w + gap) + 12.0);
    ui.push_clip(v, 0.0);
    for (i, x) in m.iter().enumerate() {
        let c = rect(r.x + i as f32 * (w + gap) - o, y + 50.0, w, h);
        if !ui.visible(c) { continue; }
        let k = id("mix", ao_library::hash(&x.name));
        let q = ui.button(k, c);
        let e = ui.on(k ^ 1, q.hover);
        ui.card(c, 18.0, a(s.ink, 0.045 + 0.04 * e), 0.06 * e);
        let sq = rect(c.x + 12.0, c.y + 12.0, 100.0, 100.0);
        collage(ui, st, sq, &x.ids, 10.0);
        if e > 0.01 { ui.fill(sq, 10.0, [0.0, 0.0, 0.0, 0.42 * e]); ui.icon(Icon::Play, sq.cx() + 1.0, sq.cy(), 28.0, [1.0, 1.0, 1.0, e]); }
        ui.text_in(sq.r() + 16.0, c.y + 18.0, w - 144.0, &x.name, style(Face::Title, 17.0), s.ink);
        let z = ui.t.shape(&x.why, style(Face::Text, 12.0).lead(1.4), Some(w - 146.0));
        ui.run(&z, sq.r() + 16.0, c.y + 44.0, s.ink2, 1.0);
        ui.text(sq.r() + 16.0, c.b() - 25.0, &format!("{} tracks", x.ids.len()), MONO, s.ink3);
        if q.clicked { st.play_mix(&x.ids); }
    }
    ui.pop_clip();
    h + 86.0
}

fn artist_art(st: &State, name: &str) -> (u64, Option<u64>) {
    let n = ao_library::norm(name);
    st.lib.artists.iter().find(|x| ao_library::norm(&x.name) == n).map(|x| (if x.art != 0 { x.art } else { x.tracks.first().and_then(|t| st.lib.get(*t)).map(art_key).unwrap_or(0) }, Some(x.key))).unwrap_or((ao_library::art::GENERATED | ao_library::hash(name) >> 1, None))
}

fn week(ui: &mut Ui, st: &mut State, r: Rect, y: f32) -> f32 {
    let w = st.stats(0);
    if w.plays == 0 { return 0.0; }
    let s = ui.skin;
    ui.text(r.x, y, "Your week", TITLE, s.ink);
    let c = rect(r.x, y + 44.0, r.w, 158.0);
    let q = ui.button(id("week", 0), c);
    let h = ui.on(id("week", 1), q.hover);
    ui.card(c, 18.0, a(s.ink, 0.045 + 0.03 * h), 0.05 * h);
    ui.text(c.x + 24.0, c.y + 18.0, &span(w.secs), style(Face::Expanded, 34.0).lead(1.2), s.ink);
    ui.text(c.x + 24.0, c.y + 64.0, &format!("{} {}", w.plays, if w.plays == 1 { "play" } else { "plays" }), BODY, s.ink2);
    if w.streak > 1 { ui.text(c.x + 24.0, c.y + 88.0, &format!("{} days in a row", w.streak), BODY, s.ink2); }
    ui.text(c.x + 24.0, c.b() - 34.0, "See everything", style(Face::Semi, 12.5), s.accent);
    let bx = c.x + c.w * 0.34;
    let bw = c.w * 0.30;
    days(ui, rect(bx, c.y + 24.0, bw, 92.0), &w.days);
    let ax = bx + bw + 44.0;
    for (i, (n, secs)) in w.artists.iter().take(3).enumerate() {
        let (k, _) = artist_art(st, n);
        let ry = c.y + 16.0 + i as f32 * 44.0;
        ui.art(k, rect(ax, ry, 34.0, 34.0), 17.0, 1.0);
        ui.text_in(ax + 46.0, ry + 1.0, c.r() - ax - 66.0, n, style(Face::Medium, 13.0), s.ink);
        ui.text(ax + 46.0, ry + 18.5, &span(*secs), style(Face::Text, 11.5), s.ink3);
    }
    if q.clicked { st.more.range = 0; st.go(View::You); }
    236.0
}

/// Bars for the last days (or weeks, when there are many), newest on the right.
fn days(ui: &mut Ui, r: Rect, d: &[f64]) {
    let s = ui.skin;
    let g = if d.len() > 60 { 7 } else { 1 };
    let v: Vec<f64> = d.chunks(g).map(|c| c.iter().sum()).collect();
    let n = v.len();
    let top = v.iter().cloned().fold(60.0, f64::max);
    let step = r.w / n as f32;
    let bw = (step - 3.0).clamp(2.0, 26.0);
    let zone = ao_library::history::zone();
    let today = (ao_library::history::now() as i64 + zone).div_euclid(86400);
    let mut tip = None;
    for (i, x) in v.iter().enumerate() {
        let k = ui.anim_from(id("day", n as u64 * 1000 + i as u64), 0.0, (*x / top) as f32, SLOW);
        let h = (r.h * k).max(3.0);
        let b = rect(r.x + (i as f32 + 0.5) * step - bw / 2.0, r.b() - h, bw, h);
        let hot = ui.hot(rect(r.x + i as f32 * step, r.y, step, r.h + 20.0));
        ui.fill(b, (bw / 2.0).min(4.0), if *x < 1.0 { a(s.ink, 0.12) } else if hot || i + 1 == n { s.accent } else { a(s.accent, 0.55) });
        if n == 7 { let wd = (today - (n - 1 - i) as i64 + 3).rem_euclid(7) as usize; ui.text_c(b.cx(), r.b() + 7.0, ["M", "T", "W", "T", "F", "S", "S"][wd], style(Face::Mono, 10.5), if i + 1 == n { s.ink } else { s.ink3 }); }
        if hot { let ago = ((n - 1 - i) * g) as i64; let l = if g > 1 { format!("{} week{} ago", ago / 7, if ago == 7 { "" } else { "s" }) } else { match ago { 0 => "Today".into(), 1 => "Yesterday".into(), d => format!("{d} days ago") } }; tip = Some((b.cx(), b.y, format!("{l}: {}", span(*x)))); }
    }
    if let Some((x, y, t)) = tip { bubble(ui, x, y - 30.0, &t); }
}
pub fn bubble(ui: &mut Ui, cx: f32, y: f32, t: &str) {
    let s = ui.skin;
    let st2 = style(Face::Medium, 11.5);
    let w = ui.t.width(t, st2) + 20.0;
    let x = (cx - w / 2.0).clamp(8.0, ui.w - w - 8.0);
    let b = rect(x, y, w, 24.0);
    ui.fill(b, 8.0, a(s.raised, 0.98)); ui.outline(b, 8.0, a(s.ink, 0.12), 1.0);
    ui.text(b.x + 10.0, b.y + 4.4, t, st2, s.ink);
}

fn charts(ui: &mut Ui, st: &mut State, r: Rect, y: f32) -> f32 {
    if !st.set.charts { return 0.0; }
    if st.more.charts.is_empty() { st.load_charts(); }
    let v = st.more.charts.clone();
    if v.is_empty() { return 0.0; }
    let s = ui.skin;
    let place = COUNTRIES.iter().find(|c| c.0 == st.set.country).map(|c| c.1).unwrap_or("your country");
    ui.text(r.x, y, "Charts", TITLE, s.ink);
    ui.text(r.x, y + 32.0, &format!("Most played on Apple Music in {place}"), BODY, s.ink3);
    let own: Vec<TrackId> = v.iter().filter_map(|c| c.hit).collect();
    let mut x = r.r();
    let w = ui.t.width(place, style(Face::Medium, 12.0)) + 24.0; x -= w;
    if ui.chip(id("ch-c", 0), x, y + 6.0, place, false).0 { st.menu = Some(Menu::Pick { what: Pick::Country, at: ui.inp.mouse, items: COUNTRIES.iter().map(|c| c.1.to_string()).collect(), sel: COUNTRIES.iter().position(|c| c.0 == st.set.country) }); }
    if !own.is_empty() { let l = format!("Play the {} you own", own.len()); let w = ui.t.width(&l, style(Face::Medium, 12.0)) + 24.0; if ui.chip(id("ch-own", 0), x - w - 8.0, y + 6.0, &l, true).0 { st.queue.shuffle = false; st.play(&own, 0); } }
    let cols = if r.w > 900.0 { 3 } else { 2 };
    let (cw, rh, n) = ((r.w - 20.0 * (cols - 1) as f32) / cols as f32, 58.0, 8usize);
    let v0 = rect(r.x - 14.0, y + 62.0, r.w + 28.0, rh * n as f32 + 6.0);
    let pages = v.len().div_ceil(n);
    let o = ui.scroll_x(id("charts", 0), v0, pages as f32 * (cw + 20.0) + 8.0);
    ui.push_clip(v0, 0.0);
    for (i, c) in v.iter().enumerate() {
        let b = rect(r.x + (i / n) as f32 * (cw + 20.0) - o, y + 64.0 + (i % n) as f32 * rh, cw, rh - 4.0);
        if !ui.visible(b) { continue; }
        let q = ui.button(id("chart", i as u64), b);
        let h = ui.on(id("charth", i as u64), q.hover);
        ui.fill(b, 12.0, a(s.ink, 0.06 * h));
        ui.text_c(b.x + 20.0, b.cy() - 10.0, &(i + 1).to_string(), style(Face::Title, 15.0), if i < 3 { s.ink } else { s.ink3 });
        let sq = rect(b.x + 42.0, b.cy() - 21.0, 42.0, 42.0);
        ui.art(if c.art != 0 { c.art } else { ao_library::art::GENERATED | ao_library::hash(&c.title) >> 1 }, sq, 7.0, 1.0);
        if h > 0.01 { ui.fill(sq, 7.0, [0.0, 0.0, 0.0, 0.5 * h]); ui.icon(if c.hit.is_some() { Icon::Play } else { Icon::Link }, sq.cx(), sq.cy(), 18.0, [1.0, 1.0, 1.0, h]); }
        let own = c.hit.is_some();
        let tw = b.w - 100.0 - if own { 26.0 } else { 0.0 };
        ui.text_in(sq.r() + 13.0, b.y + 9.0, tw, &c.title, style(Face::Semi, 13.5), s.ink);
        ui.text_in(sq.r() + 13.0, b.y + 28.0, tw, &c.artist, style(Face::Text, 12.5), s.ink2);
        if own { ui.icon(Icon::Check, b.r() - 18.0, b.cy(), 15.0, s.accent); }
        if q.clicked { match c.hit { Some(t) => st.play(&[t], 0), None => crate::more::open_url(&c.url) } }
    }
    ui.pop_clip();
    62.0 + rh * n as f32 + 44.0
}

// ---- the library as a constellation

pub struct Node { key: u64, name: String, n: usize, art: u64, x: f32, y: f32 }
pub struct Map { nodes: Vec<Node>, edges: Vec<(usize, usize, f32)> }
fn chart_map(st: &State, max: usize) -> Map {
    let lib = &st.lib;
    let mut ar: Vec<_> = lib.artists.iter().filter(|x| !x.tracks.is_empty()).collect();
    ar.sort_by_key(|x| (Reverse(x.tracks.len()), x.key)); ar.truncate(max);
    let at: std::collections::HashMap<u64, usize> = ar.iter().enumerate().map(|(i, x)| (x.key, i)).collect();
    let mut nodes: Vec<Node> = ar.iter().enumerate().map(|(i, x)| { let t = i as f32 * 2.39996; let d = ((i as f32 + 0.5) / ar.len() as f32).sqrt() * 0.8; Node { key: x.key, name: x.name.clone(), n: x.tracks.len(), art: if x.art != 0 { x.art } else { x.tracks.first().and_then(|t| lib.get(*t)).map(art_key).unwrap_or(0) }, x: t.cos() * d, y: t.sin() * d } }).collect();
    let mut w: std::collections::BTreeMap<(usize, usize), f32> = Default::default();
    let mut on: std::collections::HashMap<TrackId, Vec<usize>> = Default::default();
    for x in &ar { for t in &x.tracks { on.entry(*t).or_default().push(at[&x.key]); } }
    for v in on.values() { for a in v { for b in v { if a < b { *w.entry((*a, *b)).or_default() += 1.0; } } } }
    // Genres pull gently, and only when they are specific enough to mean something.
    let of: Vec<std::collections::HashSet<u64>> = ar.iter().map(|x| lib.genres.iter().filter(|g| g.tracks.len() < lib.tracks.len() / 3).filter(|g| g.tracks.iter().any(|t| x.tracks.contains(t))).map(|g| g.key).collect()).collect();
    for i in 0..ar.len() { for j in i + 1..ar.len() { let c = of[i].intersection(&of[j]).count(); if c > 0 { *w.entry((i, j)).or_default() += 0.22 * c.min(2) as f32; } } }
    let edges: Vec<(usize, usize, f32)> = w.into_iter().map(|((a, b), c)| (a, b, c.min(4.0))).collect();
    let k = 1.35 / (ar.len().max(1) as f32).sqrt();
    for step in 0..260 {
        let heat = 0.09 * (1.0 - step as f32 / 260.0) + 0.002;
        let mut f = vec![(0f32, 0f32); nodes.len()];
        for i in 0..nodes.len() { for j in i + 1..nodes.len() { let (dx, dy) = (nodes[i].x - nodes[j].x, nodes[i].y - nodes[j].y); let d2 = (dx * dx + dy * dy).max(1e-4); let g = k * k / d2; f[i].0 += dx * g; f[i].1 += dy * g; f[j].0 -= dx * g; f[j].1 -= dy * g; } }
        for (i, j, c) in &edges { let (dx, dy) = (nodes[*i].x - nodes[*j].x, nodes[*i].y - nodes[*j].y); let d = (dx * dx + dy * dy).sqrt(); let g = d / k * 0.10 * c; f[*i].0 -= dx * g; f[*i].1 -= dy * g; f[*j].0 += dx * g; f[*j].1 += dy * g; }
        for (n, (fx, fy)) in nodes.iter_mut().zip(&f) { let (fx, fy) = (fx - n.x * 0.5, fy - n.y * 0.5); let l = (fx * fx + fy * fy).sqrt().max(1e-5); let m = l.min(heat) / l; n.x += fx * m; n.y += fy * m; }
    }
    // Fill the frame.
    let ext = |f: &dyn Fn(&Node) -> f32| nodes.iter().map(f).fold((f32::MAX, f32::MIN), |m, v| (m.0.min(v), m.1.max(v)));
    let ((x0, x1), (y0, y1)) = (ext(&|n| n.x), ext(&|n| n.y));
    for n in &mut nodes { n.x = (n.x - x0) / (x1 - x0).max(0.01); n.y = (n.y - y0) / (y1 - y0).max(0.01); }
    // A few outliers must not squeeze everyone else together: half the place comes from rank.
    let n = nodes.len().max(2) as f32 - 1.0;
    for ax in 0..2 { let get = |q: &Node| if ax == 0 { q.x } else { q.y }; let mut o: Vec<usize> = (0..nodes.len()).collect(); o.sort_by(|a, b| get(&nodes[*a]).total_cmp(&get(&nodes[*b]))); for (r, i) in o.into_iter().enumerate() { let v = get(&nodes[i]) * 0.4 + r as f32 / n * 0.6; if ax == 0 { nodes[i].x = v } else { nodes[i].y = v } } }
    // Then nobody stands on anybody.
    let most = nodes.iter().map(|n| n.n).max().unwrap_or(1) as f32;
    let (w, h) = (1080.0, 400.0);
    let rad: Vec<f32> = nodes.iter().map(|n| 13.0 + (n.n as f32 / most).sqrt() * 30.0).collect();
    for _ in 0..160 { for i in 0..nodes.len() { for j in i + 1..nodes.len() { let (dx, dy) = ((nodes[i].x - nodes[j].x) * w, (nodes[i].y - nodes[j].y) * h); let d = dx.hypot(dy).max(0.01); let need = rad[i] + rad[j] + 9.0; if d < need { let m = (need - d) * 0.5 / d; let (mx, my) = (dx * m / w, dy * m / h); nodes[i].x += mx; nodes[i].y += my; nodes[j].x -= mx; nodes[j].y -= my; } } } for n in &mut nodes { n.x = n.x.clamp(0.0, 1.0); n.y = n.y.clamp(0.0, 1.0); } }
    Map { nodes, edges }
}

pub fn map(ui: &mut Ui, st: &mut State, r: Rect, max: usize, tag: &str) {
    if !ui.visible(r) { return; }
    let key = (st.lib.tracks.len() as u64) << 8 ^ st.lib.artists.len() as u64 ^ (max as u64) << 40;
    let m = match st.more.maps.iter().find(|m| m.0 == key) { Some(m) => m.1.clone(), None => { let m = Rc::new(chart_map(st, max)); if st.more.maps.len() > 3 { st.more.maps.clear(); } st.more.maps.push((key, m.clone())); m } };
    let s = ui.skin;
    let most = m.nodes.iter().map(|n| n.n).max().unwrap_or(1) as f32;
    let size = |n: &Node| 13.0 + (n.n as f32 / most).sqrt() * (r.h * 0.062).clamp(17.0, 34.0);
    let v = r.pad(52.0, 44.0, 52.0, 56.0);
    let t = if st.set.reduce_motion { 0.0 } else { st.drift.get() * 0.5 };
    let at: Vec<(f32, f32)> = m.nodes.iter().enumerate().map(|(i, n)| { let p = i as f32 * 1.7; (v.x + n.x * v.w + (t + p).sin() * 3.0, v.y + n.y * v.h + (t * 0.8 + p * 1.3).cos() * 3.0) }).collect();
    let near = m.nodes.iter().enumerate().filter(|(i, n)| { let d = size(n) + 5.0; ui.hot(rect(at[*i].0 - d, at[*i].1 - d, d * 2.0, d * 2.0)) }).min_by(|a, b| { let d = |i: usize| (at[i].0 - ui.inp.mouse.0).hypot(at[i].1 - ui.inp.mouse.1); d(a.0).total_cmp(&d(b.0)) }).map(|x| x.0);
    let lead = st.now.and_then(|i| st.lib.lead.get(&i)).copied();
    for (i, j, w) in &m.edges {
        let hot = near == Some(*i) || near == Some(*j);
        let c = if hot { a(s.accent, 0.8) } else { a(s.ink, if near.is_some() { 0.03 } else { (0.05 + 0.05 * w).min(0.20) }) };
        ui.line(at[*i], at[*j], if hot { 1.6 } else { 1.0 }, c, c, 0.0, 0.0);
    }
    // Names go where there is room, the biggest first.
    let mut taken: Vec<Rect> = at.iter().zip(&m.nodes).map(|(p, n)| { let d = size(n) - 3.0; rect(p.0 - d, p.1 - d, d * 2.0, d * 2.0) }).collect();
    for (i, n) in m.nodes.iter().enumerate() {
        let k = id(tag, n.key);
        let linked = near.is_none() || near == Some(i) || m.edges.iter().any(|(a, b, _)| (Some(*a) == near && *b == i) || (Some(*b) == near && *a == i));
        let al = ui.anim(k, if linked { 1.0 } else { 0.28 }, SNAP);
        let playing = lead == Some(n.key) && st.playing();
        let g = ui.anim(k ^ 1, if near == Some(i) { 1.22 } else { 1.0 }, SURGE) + if playing { 0.10 * st.listen.kick } else { 0.0 };
        let d = size(n) * g;
        let c = rect(at[i].0 - d, at[i].1 - d, d * 2.0, d * 2.0);
        ui.art(n.art, c, d, al);
        if playing { ui.outline(c.scale(1.14), d * 1.14, s.accent, 2.0); }
        if near == Some(i) || linked { let z = ui.t.fit(&n.name, style(Face::Medium, 11.5), 130.0); let b = rect(at[i].0 - z.w / 2.0 - 3.0, at[i].1 + size(n) + 4.0, z.w + 6.0, 15.0); let free = !taken.iter().any(|t| t.x < b.r() && b.x < t.r() && t.y < b.b() && b.y < t.b()); if free || near == Some(i) { taken.push(b); ui.run(&z, at[i].0 - z.w / 2.0, at[i].1 + d + 5.0, a(if near == Some(i) { s.ink } else { s.ink2 }, al), 1.0); } }
    }
    if let Some(i) = near { let n = &m.nodes[i]; let d = size(n); let q = ui.button(id(tag, n.key) ^ 5, rect(at[i].0 - d, at[i].1 - d, d * 2.0, d * 2.0)); if q.clicked { st.go(View::Artist(n.key)); } }
}

/// Listening record: this listener's history, kept on this computer.
pub fn you(ui: &mut Ui, st: &mut State, r: Rect, dy: f32, _cmd: &mut Vec<WinCmd>) {
    let s = ui.skin;
    let hk = id("you-h", 0);
    let content = ui.scroll_end(hk).max(900.0);
    let o = begin(ui, st, r, content);
    let mut y = TOP + dy - o;
    let me = st.more.profiles.me().clone();
    let c = rect(r.x, y + 4.0, 84.0, 84.0);
    let q = ui.button(id("you-face", 0), c);
    let lift = ui.on(id("you-face", 1), q.hover);
    face(ui, &me, c.scale(1.0 + 0.03 * lift));
    if q.clicked { st.more.who = true; }
    let n = if me.name.is_empty() { "Your listening".to_string() } else { me.name.clone() }.to_uppercase();
    let mut size = 76.0;
    while size > 34.0 && ui.t.width(&n, style(Face::Condensed, size)) > r.w - 420.0 { size -= 2.0; }
    ui.text(r.x + 108.0, y + 48.0 - size * 0.56, &n, style(Face::Condensed, size).lead(1.0), s.ink);
    let names = ["Week", "Month", "Year", "Always"];
    let tw: f32 = names.iter().map(|l| ui.t.width(l, style(Face::Medium, 12.5)) + 28.0).sum::<f32>() + 6.0;
    if let (Some(i), _) = ui.segments(id("you-r", 0), r.r() - tw, y + 30.0, &names, st.more.range) { st.more.range = i; }
    y += 120.0;
    let w = st.stats(st.more.range);
    if w.plays == 0 {
        ui.text(r.x, y + 20.0, if st.more.hist.is_empty() { "This page fills in as you listen." } else { "Nothing played in this time." }, TITLE, s.ink);
        ui.text(r.x, y + 56.0, "Everything here is worked out on this computer and stays on it.", style(Face::Text, 14.0), s.ink2);
        ui.scroll(hk, rect(0.0, 0.0, 0.0, 0.0), 700.0);
        ui.pop_clip();
        return;
    }
    // Headline numbers
    let cells = [(span(w.secs), "listened"), (w.plays.to_string(), "plays"), (w.tracks.len().to_string(), "different tracks"), (w.first_heard.to_string(), "first listens"), (w.streak.to_string(), "days in a row")];
    // The time is the longest, so it gets more room; every number is then set at one size.
    let cw = r.w / (cells.len() as f32 + 0.7);
    let at = |i: usize| if i == 0 { (r.x, cw * 1.7) } else { (r.x + cw * (i as f32 + 0.7), cw) };
    let mut z = 34.0;
    while z > 18.0 && cells.iter().enumerate().any(|(i, (v, _))| ui.t.width(v, style(Face::Expanded, z)) > at(i).1 - 18.0) { z -= 1.0; }
    for (i, (v, l)) in cells.iter().enumerate() { let (x, w) = at(i); ui.text(x, y + 34.0 - z, v, style(Face::Expanded, z).lead(1.2), s.ink); ui.text_in(x + 1.0, y + 46.0, w - 14.0, l, BODY, s.ink2); }
    y += 96.0;
    let gap = 20.0;
    let clockw = (r.w * 0.32).clamp(250.0, 330.0);
    let c = rect(r.x, y, r.w - clockw - gap, 300.0);
    ui.card(c, 18.0, a(s.ink, 0.04), 0.0);
    ui.text(c.x + 22.0, c.y + 18.0, if w.days.len() > 60 { "Week by week" } else { "Day by day" }, TITLE, s.ink);
    days(ui, rect(c.x + 22.0, c.y + 84.0, c.w - 44.0, c.h - 122.0), &w.days);
    let c = rect(c.r() + gap, y, clockw, 300.0);
    ui.card(c, 18.0, a(s.ink, 0.04), 0.0);
    ui.text(c.x + 22.0, c.y + 18.0, "Your hours", TITLE, s.ink);
    // A clock of the day: midnight at the top, each hour as long as it was listened to.
    let (cx, cy, r0) = (c.cx(), c.y + 168.0, 32.0);
    let top = w.hours.iter().cloned().fold(1.0, f64::max);
    let mut tip = None;
    for i in 0..24 {
        let f = (w.hours[i] / top) as f32;
        let f = ui.anim_from(id("hour", i as u64), 0.0, f, SLOW);
        let an = i as f32 / 24.0 * std::f32::consts::TAU + std::f32::consts::TAU / 48.0;
        let len = 5.0 + f * 44.0;
        let (sn, cs) = (an.sin(), -an.cos());
        let (dx, dy2) = (ui.inp.mouse.0 - cx, ui.inp.mouse.1 - cy);
        let hot = ui.hot(c) && dx.hypot(dy2) < 94.0 && (((dx.atan2(-dy2) / std::f32::consts::TAU + 1.0).fract() * 24.0) as usize) == i;
        let col = if hot { s.ink } else if w.hours[i] > 0.0 { a(s.accent, 0.45 + 0.55 * f) } else { a(s.ink, 0.12) };
        ui.line((cx + sn * r0, cy + cs * r0), (cx + sn * (r0 + len), cy + cs * (r0 + len)), 7.0, col, col, 0.0, 0.0);
        if hot { tip = Some(format!("{i:02}:00, {}", span(w.hours[i]))); }
    }
    for (h, dx, dy2) in [("0", 0.0, -97.0), ("6", 97.0, 0.0), ("12", 0.0, 97.0), ("18", -97.0, 0.0)] { ui.text_c(cx + dx, cy + dy2 - 7.6, h, MONO, s.ink3); }
    if let Some(t) = tip { bubble(ui, ui.inp.mouse.0, ui.inp.mouse.1 - 40.0, &t); }
    y += 324.0;
    // Top lists
    let col = (r.w - gap) / 2.0;
    let rowsn = 6;
    let ch = 66.0 + rowsn as f32 * 50.0;
    let c = rect(r.x, y, col, ch);
    ui.card(c, 18.0, a(s.ink, 0.04), 0.0);
    ui.text(c.x + 22.0, c.y + 18.0, "Artists", TITLE, s.ink);
    let most = w.artists.first().map(|x| x.1).unwrap_or(1.0).max(1.0);
    for (i, (n, secs)) in w.artists.iter().take(rowsn).enumerate() {
        let b = rect(c.x + 12.0, c.y + 56.0 + i as f32 * 50.0, c.w - 24.0, 46.0);
        let (k, open) = artist_art(st, n);
        let q = ui.button(id("ya", i as u64), b); let h = ui.on(id("yah", i as u64), q.hover);
        ui.fill(b, 11.0, a(s.ink, 0.06 * h));
        ui.art(k, rect(b.x + 8.0, b.y + 5.0, 36.0, 36.0), 18.0, 1.0);
        ui.text_in(b.x + 56.0, b.y + 6.0, b.w - 150.0, n, style(Face::Medium, 13.5), s.ink);
        let e = ui.anim_from(id("yab", i as u64), 0.0, (*secs / most) as f32, SLOW);
        ui.fill(rect(b.x + 56.0, b.y + 31.0, (b.w - 150.0) * e, 4.0), 2.0, s.accent);
        ui.text_r(b.r() - 10.0, b.cy() - 7.6, &span(*secs), MONO, s.ink2);
        if q.clicked { if let Some(k) = open { st.go(View::Artist(k)); } }
    }
    let c = rect(r.x + col + gap, y, col, ch);
    ui.card(c, 18.0, a(s.ink, 0.04), 0.0);
    ui.text(c.x + 22.0, c.y + 18.0, "Tracks", TITLE, s.ink);
    let ids: Vec<TrackId> = w.tracks.iter().map(|t| t.0).filter(|i| st.lib.get(*i).is_some()).take(50).collect();
    if ids.len() > 1 && ui.pill(id("yt-play", 0), c.r() - 100.0, c.y + 12.0, Some(Icon::Play), "Play", false).0 { st.queue.shuffle = false; st.play(&ids, 0); }
    for (i, (tid, n, ar, times, _)) in w.tracks.iter().take(rowsn).enumerate() {
        let b = rect(c.x + 12.0, c.y + 56.0 + i as f32 * 50.0, c.w - 24.0, 46.0);
        let q = ui.button(id("yt", i as u64), b); let h = ui.on(id("yth", i as u64), q.hover);
        ui.fill(b, 11.0, a(s.ink, 0.06 * h));
        let k = st.lib.get(*tid).map(art_key).unwrap_or(ao_library::art::GENERATED | *tid >> 1);
        ui.art(k, rect(b.x + 8.0, b.y + 5.0, 36.0, 36.0), 7.0, 1.0);
        ui.text_in(b.x + 56.0, b.y + 5.0, b.w - 130.0, n, style(Face::Medium, 13.5), s.ink);
        ui.text_in(b.x + 56.0, b.y + 24.0, b.w - 130.0, &show_artists(ar), style(Face::Text, 12.0), s.ink3);
        ui.text_r(b.r() - 10.0, b.cy() - 7.6, &format!("{times}×"), MONO, s.ink2);
        if q.clicked && st.lib.get(*tid).is_some() { st.play(&[*tid], 0); }
    }
    y += ch + 26.0;
    if !w.genres.is_empty() {
        ui.text(r.x, y, "Genres", TITLE, s.ink);
        let total: f64 = w.genres.iter().map(|g| g.1).sum::<f64>().max(1.0);
        let (mut x, mut gy) = (r.x, y + 42.0);
        for (i, (n, v)) in w.genres.iter().take(18).enumerate() { let l = format!("{n}  {:.0}%", (v / total * 100.0).max(1.0)); let cw = ui.t.width(&l, style(Face::Medium, 12.0)) + 24.0; if x + cw > r.r() { x = r.x; gy += 36.0; } if ui.chip(id("yg", i as u64), x, gy, &l, false).0 { if let Some(g) = st.lib.genres.iter().find(|g| g.name.eq_ignore_ascii_case(n)) { let k = g.key; st.go(View::Group(0, k)); } } x += cw + 8.0; }
        y = gy + 56.0;
    }
    ui.scroll(hk, rect(0.0, 0.0, 0.0, 0.0), y + o - dy + ui.foot);
    ui.pop_clip();
}

/// Choose what the home page shows, and in which order.
pub fn arrange(ui: &mut Ui, st: &mut State) {
    let e = ui.anim(id("arr", 0), (st.more.edit_home && st.view == View::Listen && !st.open) as u8 as f32, NAV).clamp(0.0, 1.0);
    if e < 0.01 { return; }
    let s = ui.skin;
    let mut v = order(st);
    let (w, h) = (330.0, 74.0 + v.len() as f32 * 44.0);
    let r = rect(ui.w - w - 30.0, 96.0 - 10.0 * (1.0 - e), w, h);
    ui.block(r);
    ui.fade = e;
    ui.glass(r, 20.0, 0.92, 0.0);
    ui.text(r.x + 22.0, r.y + 18.0, "Your home page", TITLE, s.ink);
    if ui.icon_button(id("arr-x", 0), Icon::Close, r.r() - 28.0, r.y + 32.0, 15.0, false) { st.more.edit_home = false; }
    let mut act: Option<(usize, i32)> = None;
    let n = v.len();
    for (i, (k, on)) in v.iter().enumerate() {
        let y = r.y + 60.0 + ui.anim(id("arr-y", ao_library::hash(k)), i as f32 * 44.0, NAV);
        let l = HOME.iter().find(|h| h.0 == k).map(|h| h.1).unwrap_or("");
        ui.text(r.x + 22.0, y + 11.0, l, style(Face::Medium, 13.5), if *on { s.ink } else { s.ink3 });
        if i > 0 && ui.icon_button(id("arr-u", ao_library::hash(k)), Icon::Up, r.r() - 122.0, y + 20.0, 15.0, false) { act = Some((i, -1)); }
        if i + 1 < n && ui.icon_button(id("arr-d", ao_library::hash(k)), Icon::Down, r.r() - 92.0, y + 20.0, 15.0, false) { act = Some((i, 1)); }
        if ui.toggle(id("arr-t", ao_library::hash(k)), r.r() - 64.0, y + 8.0, *on) { act = Some((i, 0)); }
    }
    if let Some((i, d)) = act { if d == 0 { v[i].1 = !v[i].1; } else { v.swap(i, (i as i32 + d) as usize); } st.set.home = v; st.save_soon(); }
    ui.fade = 1.0;
}
