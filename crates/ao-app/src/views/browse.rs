use super::{shell::WinCmd, *};
use ao_library::{Album, Library};
use std::cmp::Reverse;

pub const TOP: f32 = 58.0;

/// Page heading in the brand's condensed display face.
pub fn heading(ui: &mut Ui, x: f32, y: f32, max: f32, s: &str) { let c = ui.head; let t = s.to_uppercase(); let mut d = DISPLAY; while d.size > 48.0 && ui.t.width(&t, d) > max { d.size -= 2.0; } let r = ui.t.fit(&t, d, max); ui.run(&r, x, y + (DISPLAY.size - d.size) * 0.8, c, 1.0); }

pub fn begin(ui: &mut Ui, st: &State, r: Rect, content: f32) -> f32 {
    page_clip(ui, st, r);
    ui.scroll(id("page-scroll", st.view_n), r.pad(0.0, 0.0, -24.0, 0.0), content)
}

pub fn empty(ui: &mut Ui, st: &State, r: Rect, cmd: &mut Vec<WinCmd>) {
    let s = ui.skin;
    let y = r.cy() - 150.0;
    ui.icon(Icon::Logo, r.x + 60.0, y, 132.0, [1.0; 4]);
    heading(ui, r.x, y + 84.0, r.w, "Bring your music");
    ui.text(r.x + 2.0, y + 190.0, "Choose the folder your music lives in. AO reads it in place and never changes your files.", style(Face::Text, 15.0), s.ink2);
    if let Some(p) = &st.scanning { ui.text(r.x + 2.0, y + 232.0, &format!("Reading {} of {}", p.done.load(std::sync::atomic::Ordering::Relaxed), p.total.load(std::sync::atomic::Ordering::Relaxed)), MONO, s.ink); ui.moving = true; }
    else if ui.pill(id("add", 0), r.x, y + 228.0, Some(Icon::Folder), "Choose folder", true).0 { cmd.push(WinCmd::AddFolder); }
}

fn album_tile(ui: &mut Ui, st: &mut State, k: Id, x: f32, y: f32, w: f32, al: &Album) {
    let lib = st.lib.clone();
    let art = al.tracks.first().and_then(|t| lib.get(*t)).map(|t| if al.art != 0 { al.art } else { art_key(t) }).unwrap_or(0);
    let (open, play) = tile(ui, k, x, y, w, art, &al.title, &al.artist, tag_of(al.quality).as_deref(), false);
    if play { st.play(&al.tracks, 0); } else if open { st.go(View::Album(al.key)); }
}

pub fn shelf(ui: &mut Ui, st: &mut State, r: Rect, y: f32, title: &str, albums: &[Album]) -> f32 {
    if albums.is_empty() { return 0.0; }
    let c = ui.skin.ink;
    ui.text(r.x, y, title, TITLE, c);
    let (w, gap) = (172.0, 20.0);
    let v = rect(r.x - 14.0, y + 36.0, r.w + 28.0, w + 74.0);
    if ui.visible(v) {
        let k = id("shelf", ao_library::hash(title));
        let o = ui.scroll_x(k, v, albums.len() as f32 * (w + gap) + 8.0);
        ui.push_clip(v, 0.0);
        for (i, al) in albums.iter().enumerate() { album_tile(ui, st, k ^ al.key, r.x + i as f32 * (w + gap) - o, y + 50.0, w, al); }
        ui.pop_clip();
    }
    w + 148.0
}

pub fn pick(lib: &Library, ids: impl Iterator<Item = TrackId>, n: usize) -> Vec<Album> {
    let mut seen = std::collections::HashSet::new();
    ids.filter_map(|i| lib.album_of.get(&i)).filter(|i| seen.insert(**i)).take(n).map(|i| lib.albums[*i].clone()).collect()
}

/// Where a cover should lean, following the pointer.
pub fn tilt(ui: &mut Ui, r: Rect, still: bool) -> (f32, f32) {
    let m = ui.inp.mouse;
    let (mut tx, mut ty) = (0.0, 0.0);
    if ui.hot(r) && !still { tx = (m.1 - r.cy()) / r.h * 0.34; ty = (m.0 - r.cx()) / r.w * -0.34; }
    (ui.anim(id("tiltx", r.w as u64), tx, SURGE), ui.anim(id("tilty", r.w as u64), ty, SURGE))
}

fn grid(r: Rect, min: f32) -> (usize, f32, f32) { let gap = 22.0; let n = ((r.w + gap) / (min + gap)).floor().max(2.0); (n as usize, (r.w - gap * (n - 1.0)) / n, gap) }

pub const TABS: [&str; 8] = ["Albums", "Tracks", "Artists", "Genres", "Years", "Folders", "Playlists", "Map"];
const SORTS: [&[&str]; 2] = [&["Title", "Artist", "Year", "Date added", "Quality"], &["Title", "Artist", "Album", "Year", "Date added", "Length", "Quality", "Most played", "Rating"]];

/// Filter, find and order; kept until something it depends on changes.
fn arrange_library(st: &mut State) {
    let lib = st.lib.clone();
    let find = st.more.find.trim().to_lowercase();
    let which = (st.tab == 1) as usize;
    let sig = ao_library::hash(&format!("{find}|{}|{}|{}|{}|{}", which, st.set.sort[which], st.set.desc[which], if st.filter == 4 { st.user.favourites.len() } else { 0 }, st.user.ratings.len())) as usize;
    let key = (st.filter, st.view_n, lib.tracks.len(), sig);
    if st.shown.0 == key { return; }
    let hit = |x: &str| x.to_lowercase().contains(&find);
    let keep = |t: &Track| match st.filter { 1 => t.hires(), 2 => !t.lossy, 3 => t.dsd, 4 => st.user.favourites.contains(&t.id), _ => true };
    let low = |s: &str| { let l = s.to_lowercase(); l.strip_prefix("the ").map(str::to_string).unwrap_or(l) };
    let mut tr: Vec<&Track> = lib.tracks.iter().filter(|t| keep(t) && (find.is_empty() || hit(&t.title) || hit(&t.artist) || hit(&t.album) || hit(&t.genre))).collect();
    let base = |t: &&Track| (low(&t.artist), low(&t.album), t.disc_no, t.track_no);
    match st.set.sort[1] {
        1 => tr.sort_by_cached_key(|t| (low(&t.artist), low(&t.title))), 2 => tr.sort_by_cached_key(|t| (low(&t.album), t.disc_no, t.track_no, low(&t.title))), 3 => tr.sort_by_cached_key(|t| (Reverse(t.year), base(t))), 4 => tr.sort_by_cached_key(|t| (Reverse(t.added), base(t))),
        5 => tr.sort_by(|a, b| b.secs.total_cmp(&a.secs)), 6 => tr.sort_by_cached_key(|t| (Reverse((t.dsd, !t.lossy, t.rate, t.bits, t.bitrate)), base(t))), 7 => tr.sort_by_cached_key(|t| (Reverse(st.user.plays.get(&t.id).copied().unwrap_or(0)), base(t))), 8 => tr.sort_by_cached_key(|t| (Reverse(st.user.ratings.get(&t.id).copied().unwrap_or(0)), base(t))),
        _ => tr.sort_by_cached_key(|t| (low(&t.title), low(&t.artist))),
    }
    let mut al: Vec<usize> = lib.albums.iter().enumerate().filter(|(_, x)| (find.is_empty() || hit(&x.title) || hit(&x.artist)) && x.tracks.iter().any(|t| lib.get(*t).is_some_and(&keep))).map(|x| x.0).collect();
    let g = |i: &usize| &lib.albums[*i];
    match st.set.sort[0] { 1 => al.sort_by_cached_key(|i| (low(&g(i).artist), g(i).year, low(&g(i).title))), 2 => al.sort_by_cached_key(|i| (Reverse(g(i).year), low(&g(i).title))), 3 => al.sort_by_cached_key(|i| (Reverse(g(i).added), low(&g(i).title))), 4 => al.sort_by_cached_key(|i| (Reverse((g(i).quality.0 == 1, g(i).quality.1, g(i).quality.0)), low(&g(i).title))), _ => al.sort_by_cached_key(|i| low(&g(i).title)) }
    let mut ids: Vec<TrackId> = tr.iter().map(|t| t.id).collect();
    if st.set.desc[1] { ids.reverse(); }
    if st.set.desc[0] { al.reverse(); }
    st.shown = (key, std::rc::Rc::new(ids), std::rc::Rc::new(al));
}

pub fn library(ui: &mut Ui, st: &mut State, r: Rect, dy: f32, cmd: &mut Vec<WinCmd>) {
    let lib = st.lib.clone();
    if lib.tracks.is_empty() { empty(ui, st, r, cmd); return; }
    arrange_library(st);
    let (ids, albums) = (st.shown.1.clone(), st.shown.2.clone());
    let find = st.more.find.trim().to_lowercase();
    let (n, tw, gap) = grid(r, 168.0);
    let artists: Vec<usize> = if st.tab == 2 { (0..lib.artists.len()).filter(|i| find.is_empty() || lib.artists[*i].name.to_lowercase().contains(&find)).collect() } else { vec![] };
    let groups: Vec<&ao_library::Group> = match st.tab { 3 => lib.genres.iter(), 4 => lib.years.iter(), 5 => lib.folders.iter(), _ => [].iter() }.filter(|g| find.is_empty() || g.name.to_lowercase().contains(&find)).collect();
    let cell = tw + 74.0;
    // The filter sits beside the tabs, or on a line of its own when they fill the page.
    let tabs: f32 = TABS.iter().map(|l| ui.t.width(l, style(Face::Medium, 12.5)) + 28.0).sum::<f32>() + 6.0;
    let below = r.w - tabs - 16.0 <= 130.0 && st.tab < 6;
    let more = if below { if st.tab < 2 { 46.0 } else { 38.0 } } else { 0.0 };
    let head = TOP + 186.0 + more;
    let body = match st.tab { 0 => albums.len().div_ceil(n) as f32 * cell, 1 => ids.len() as f32 * ROW, 2 => artists.len().div_ceil(n) as f32 * cell, 3..=5 => groups.len().div_ceil(n) as f32 * cell, 6 => (st.user.playlists.len() + 1) as f32 * 76.0, _ => 540.0 };
    let foot = ui.foot;
    let o = begin(ui, st, r, head + body + foot);
    let y = TOP + dy - o;
    let s = ui.skin;
    let total: f64 = lib.tracks.iter().map(|t| t.secs).sum();
    let sum = format!("{} tracks   {} albums   {} hours", lib.tracks.len(), lib.albums.len(), (total / 3600.0).round());
    let sw = ui.t.width(&sum, MONO);
    heading(ui, r.x - 3.0, y, r.w - sw - 24.0, "Library");
    ui.text_r(r.r(), y + 66.0, &sum, MONO, s.ink3);
    if let Some(p) = &st.scanning { ui.moving = true; let t = format!("Reading {}/{}", p.done.load(std::sync::atomic::Ordering::Relaxed), p.total.load(std::sync::atomic::Ordering::Relaxed)); ui.text_r(r.r() - 40.0, y + 33.0, &t, MONO, s.accent); }
    else if let Some(j) = &st.more.covers { ui.moving = true; let t = format!("Finding artwork {}/{}", j.done.load(std::sync::atomic::Ordering::Relaxed), j.total.load(std::sync::atomic::Ordering::Relaxed)); ui.text_r(r.r() - 40.0, y + 33.0, &t, MONO, s.accent); }
    if ui.icon_button(id("lib-ref", 0), Icon::Refresh, r.r() - 14.0, y + 41.0, 17.0, st.scanning.is_some()) { st.scan(); if let Some(v) = st.more.servers.first().cloned() { st.server_sync(v); } }
    let (hit, w) = ui.segments(id("lib-tab", 0), r.x, y + 102.0, &TABS, st.tab);
    if let Some(i) = hit { st.tab = i; st.more.find.clear(); let k = id("page-scroll", st.view_n); ui.scroll_to(k, 0.0); }
    if st.tab < 7 {
        // Find within what is on screen.
        let fw = (r.w - w - 16.0).min(230.0);
        let (fx, fy, fw) = if below { (r.x, y + if st.tab < 2 { 188.0 } else { 146.0 }, r.w) } else { (r.r() - fw, y + 102.0, fw) };
        let mut q = st.more.find.clone();
        if st.tab != 6 && ui.field(id("lib-find", 0), rect(fx, fy, fw, 34.0), &mut q, "Filter", Some(Icon::Search)) { st.more.find = q; }
    }
    if st.tab < 2 {
        let which = st.tab;
        let mut x = r.x;
        for (i, l) in ["Everything", "Hi-res", "Lossless", "DSD", "Favourites"].iter().enumerate() { let (hit, w) = ui.chip(id("filt", i as u64), x, y + 147.0, l, st.filter == i); if hit { st.filter = i; } x += w + 7.0; }
        let (sel, desc) = (st.set.sort[which].min(SORTS[which].len() - 1), st.set.desc[which]);
        x += 10.0;
        let (hit, w) = ui.chip(id("lib-sort", 0), x, y + 147.0, &format!("Sort: {}{}", SORTS[which][sel], if desc { ", reversed" } else { "" }), false);
        if hit { st.menu = Some(Menu::Pick { what: crate::more::Pick::Sort(which), at: ui.inp.mouse, items: SORTS[which].iter().map(|s| s.to_string()).collect(), sel: Some(sel) }); }
        x += w + 7.0;
        if ids.len() > 1 && x < r.r() - 90.0 { if ui.chip(id("lib-shuf", 0), x, y + 147.0, "Shuffle these", false).0 { let v: Vec<TrackId> = if which == 1 { ids.to_vec() } else { albums.iter().flat_map(|i| lib.albums[*i].tracks.clone()).collect() }; st.shuffle_all(&v); } }
    }
    let y = y + if matches!(st.tab, 0 | 1) { 196.0 } else { 160.0 } + more;
    let vis = ui.clip();
    let first = |h: f32| (((vis.y - y) / h).floor().max(0.0) as usize, ((vis.b() - y) / h).ceil().max(0.0) as usize);
    let none = match st.tab { 0 => albums.is_empty(), 1 => ids.is_empty(), 2 => artists.is_empty(), 3..=5 => groups.is_empty(), _ => false };
    if none { ui.text(r.x, y + 10.0, if st.more.find.is_empty() { "Nothing here yet" } else { "Nothing matches that" }, TITLE, s.ink2); }
    match st.tab {
        0 => { let (a0, b0) = first(cell); for i in a0 * n..(b0 * n).min(albums.len()) { let al = &lib.albums[albums[i]]; album_tile(ui, st, id("al", al.key), r.x + (i % n) as f32 * (tw + gap), y + (i / n) as f32 * cell, tw, al); } }
        1 => { rows(ui, st, r.x - 10.0, y, r.w + 20.0, &ids, RowOpt { number: false, album: true, list: None }); }
        2 => { let (a0, b0) = first(cell); for i in a0 * n..(b0 * n).min(artists.len()) {
            let x = &lib.artists[artists[i]];
            let art = if x.art != 0 { x.art } else { x.tracks.first().and_then(|t| lib.get(*t)).map(art_key).unwrap_or(0) };
            if tile(ui, id("ar", x.key), r.x + (i % n) as f32 * (tw + gap), y + (i / n) as f32 * cell, tw, art, &x.name, &count(x.tracks.len()), None, true).0 { st.go(View::Artist(x.key)); }
        } }
        3..=5 => { let (a0, b0) = first(cell); let kind = st.tab as u8 - 3; for i in a0 * n..(b0 * n).min(groups.len()) {
            let g = groups[i];
            let b = rect(r.x + (i % n) as f32 * (tw + gap), y + (i / n) as f32 * cell, tw, tw + 46.0);
            let q = ui.button(id("gr", g.key), b); let h = ui.on(id("grh", g.key), q.hover);
            let c = rect(b.x, b.y - 3.0 * h, tw, tw);
            ui.shadow(c, 10.0, 14.0 + 12.0 * h, 6.0 + 6.0 * h, 0.30);
            home::collage(ui, st, c, &g.tracks, 10.0);
            // The name sits on the covers, so the grid reads at a glance.
            ui.grad(rect(c.x, c.b() - tw * 0.5, tw, tw * 0.5), 10.0, [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.62]);
            ui.text_in(b.x, b.y + tw + 10.0, tw, &g.name, HEAD, s.ink);
            ui.text_in(b.x, b.y + tw + 29.0, tw, &count(g.tracks.len()), BODY, s.ink2);
            if q.clicked { st.go(View::Group(kind, g.key)); }
        } }
        6 => {
            let lists: Vec<(u64, String, Vec<TrackId>)> = st.user.playlists.iter().map(|p| (p.id, p.name.clone(), p.tracks.clone())).collect();
            for (i, (pid, name, tr)) in lists.iter().enumerate() {
                let b = rect(r.x, y + i as f32 * 76.0, r.w, 68.0);
                let q = ui.button(id("pl", *pid), b);
                let h = ui.on(id("plh", *pid), q.hover);
                ui.card(b, 16.0, a(s.ink, 0.04 + 0.04 * h), 0.06 * h);
                home::collage(ui, st, rect(b.x + 12.0, b.y + 10.0, 48.0, 48.0), tr, 8.0);
                ui.text_in(b.x + 76.0, b.y + 14.0, b.w - 110.0, name, HEAD, s.ink);
                let secs: f64 = tr.iter().filter_map(|i| lib.get(*i)).map(|t| t.secs).sum();
                ui.text(b.x + 76.0, b.y + 35.0, &if tr.is_empty() { "Empty".into() } else { format!("{}, {}", count(tr.len()), span(secs)) }, BODY, s.ink3);
                if q.clicked { st.go(View::Playlist(*pid)); }
            }
            let by = y + lists.len() as f32 * 76.0 + 8.0;
            let (hit, w) = ui.pill(id("pl-new", 0), r.x, by, Some(Icon::Plus), "New playlist", true);
            if hit { let p = st.new_playlist(None); st.go(View::Playlist(p)); }
            if ui.pill(id("pl-imp", 0), r.x + w + 10.0, by, Some(Icon::Folder), "Import playlists", false).0 { cmd.push(WinCmd::ImportLists); }
            ui.text_in(r.x + 2.0, by + 50.0, r.w, "Reads M3U, PLS, XSPF, JSON, and the CSV files that Spotify and Apple Music exporters make", BODY, s.ink3);
        }
        _ => home::map(ui, st, rect(r.x, y - 6.0, r.w, (ui.h - foot - 200.0).max(420.0)), 90, "map"),
    }
    ui.pop_clip();
}
pub fn count(n: usize) -> String { if n == 1 { "1 track".into() } else { format!("{n} tracks") } }

pub fn group(ui: &mut Ui, st: &mut State, r: Rect, dy: f32, kind: u8, key: u64) {
    let lib = st.lib.clone();
    let Some(g) = [&lib.genres, &lib.years, &lib.folders][kind.min(2) as usize].iter().find(|g| g.key == key) else { st.back(); return };
    let als = pick(&lib, g.tracks.iter().copied(), 40);
    let art = g.art.first().copied().unwrap_or_else(|| g.tracks.first().and_then(|t| lib.get(*t)).map(art_key).unwrap_or(0));
    let ft = ui.foot;
    let o = begin(ui, st, r, TOP + 660.0 + g.tracks.len() as f32 * ROW + ft);
    let mut y = TOP + dy - o;
    let sub = if als.len() == 1 { "1 album".to_string() } else { format!("{} albums", als.len()) };
    y += masthead(ui, st, r, y, art, ["Genre", "Years", "Folder"][kind.min(2) as usize], &g.name, &sub, &meta(&lib, &g.tracks, 0), &g.tracks, false);
    y += shelf(ui, st, r, y, "Albums", &als);
    rows(ui, st, r.x - 10.0, y, r.w + 20.0, &g.tracks, RowOpt { number: false, album: true, list: None });
    ui.pop_clip();
}

fn masthead(ui: &mut Ui, st: &mut State, r: Rect, y: f32, art: u64, kind: &str, title: &str, sub: &str, meta: &str, ids: &[TrackId], round: bool) -> f32 {
    let s = ui.skin;
    let d = (r.w * 0.24).clamp(180.0, 268.0);
    let q = ui.button(id("back", 0), rect(r.x - 6.0, y - 30.0, 80.0, 30.0));
    ui.icon(Icon::Back, r.x + 4.0, y - 15.0, 17.0, if q.hover { s.ink } else { s.ink2 });
    ui.text(r.x + 18.0, y - 24.0, "Back", style(Face::Medium, 13.0), if q.hover { s.ink } else { s.ink2 });
    if q.clicked { if st.stack.is_empty() { st.go(View::Library); } else { st.back(); } }
    let c = rect(r.x, y + 14.0, d, d);
    let rad = if round { d / 2.0 } else { 14.0 };
    ui.shadow(c, rad, 30.0, 14.0, 0.5);
    ui.art(art, c, rad, 1.0);
    let x = c.r() + 38.0;
    let w = r.r() - x;
    section(ui, x, c.y + 4.0, kind);
    let up = title.to_uppercase();
    let mut size = 60.0;
    let run = loop { let z = ui.t.shape(&up, style(Face::Expanded, size).lead(1.02), Some(w)); let long = up.split_whitespace().map(|v| ui.t.width(v, style(Face::Expanded, size))).fold(0.0, f32::max); if (z.lines <= 2 && z.h <= d - 128.0 && long <= w) || size <= 28.0 { break z; } size -= 4.0; };
    ui.run(&run, x, c.y + 26.0, s.ink, 1.0);
    let my = c.y + 26.0 + run.h + 10.0;
    ui.text_in(x, my, w, sub, style(Face::Medium, 16.0), s.ink2);
    ui.text_in(x, my + 27.0, w, meta, MONO, s.ink3);
    // Beside the cover's foot, unless a long title has pushed everything further down.
    let by = (c.b() - 38.0).max(my + 56.0);
    let (hit, bw) = ui.pill(id("m-play", 0), x, by, Some(Icon::Play), "Play", true);
    if hit { st.queue.shuffle = false; st.play(ids, 0); }
    let mut bx = x + bw + 10.0;
    if ids.len() > 1 { let (hit, sw) = ui.pill(id("m-shuf", 0), bx, by, Some(Icon::Shuffle), "Shuffle", false); if hit { st.shuffle_all(ids); } bx += sw + 10.0; }
    let mut by = by;
    let away = st.dl_missing(ids);
    if !away.is_empty() {
        let going = st.more.down.items().iter().filter(|i| away.contains(&i.track.id) && matches!(i.state(), ao_net::download::State::Waiting | ao_net::download::State::Going)).count();
        let l = if going > 0 { format!("{going} to go") } else { "Download".into() };
        if bx + ui.t.width(&l, style(Face::Semi, 13.0)) + 58.0 > r.r() { bx = x; by += 46.0; }
        if ui.pill(id("m-down", 0), bx, by, Some(Icon::Save), &l, false).0 && going == 0 { st.download(&away); }
    }
    (by + 38.0 - y - 14.0).max(d) + 44.0
}
fn meta(lib: &Library, ids: &[TrackId], year: u32) -> String {
    let secs: f64 = ids.iter().filter_map(|i| lib.get(*i)).map(|t| t.secs).sum();
    let best = ids.iter().filter_map(|i| lib.get(*i)).max_by_key(|t| (t.rate, t.bits)).map(|t| t.format()).unwrap_or_default();
    [if year > 0 { year.to_string() } else { String::new() }, count(ids.len()), span(secs), best].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("   ")
}

pub fn album(ui: &mut Ui, st: &mut State, r: Rect, dy: f32, key: u64) {
    let lib = st.lib.clone();
    let Some(al) = lib.album(key) else { st.back(); return };
    let art = if al.art != 0 { al.art } else { al.tracks.first().and_then(|t| lib.get(*t)).map(art_key).unwrap_or(0) };
    let ft = ui.foot;
    let o = begin(ui, st, r, TOP + 330.0 + al.tracks.len() as f32 * ROW + ft);
    let mut y = TOP + dy - o;
    y += masthead(ui, st, r, y, art, "Album", &al.title, &al.artist, &meta(&lib, &al.tracks, al.year), &al.tracks, false);
    rows(ui, st, r.x - 10.0, y, r.w + 20.0, &al.tracks, RowOpt { number: true, album: false, list: None });
    ui.pop_clip();
}
pub fn artist(ui: &mut Ui, st: &mut State, r: Rect, dy: f32, key: u64) {
    let lib = st.lib.clone();
    let Some(ar) = lib.artist(key) else { st.back(); return };
    let art = if ar.art != 0 { ar.art } else { ar.tracks.first().and_then(|t| lib.get(*t)).map(art_key).unwrap_or(0) };
    let als = pick(&lib, ar.tracks.iter().copied(), 40);
    let ft = ui.foot;
    let o = begin(ui, st, r, TOP + 330.0 + 330.0 + ar.tracks.len() as f32 * ROW + ft);
    let mut y = TOP + dy - o;
    let sub = if als.len() == 1 { "1 album in your library".to_string() } else { format!("{} albums in your library", als.len()) };
    y += masthead(ui, st, r, y, art, "Artist", &ar.name, &sub, &meta(&lib, &ar.tracks, 0), &ar.tracks, true);
    y += shelf(ui, st, r, y, "Albums", &als);
    rows(ui, st, r.x - 10.0, y, r.w + 20.0, &ar.tracks, RowOpt { number: false, album: true, list: None });
    ui.pop_clip();
}
pub fn playlist(ui: &mut Ui, st: &mut State, r: Rect, dy: f32, key: u64, cmd: &mut Vec<WinCmd>) {
    let lib = st.lib.clone();
    let Some(p) = st.user.playlists.iter().find(|p| p.id == key).cloned() else { st.go(View::Library); return };
    let ids: Vec<_> = p.tracks.iter().copied().filter(|i| lib.get(*i).is_some()).collect();
    let art = ids.first().and_then(|t| lib.get(*t)).map(art_key).unwrap_or(ao_library::art::GENERATED | key);
    let ft = ui.foot + if p.missing.is_empty() { 0.0 } else { 90.0 + p.missing.len() as f32 * 30.0 };
    let o = begin(ui, st, r, TOP + 390.0 + ids.len() as f32 * ROW + ft);
    let mut y = TOP + dy - o;
    y += masthead(ui, st, r, y, art, "Playlist", &p.name, "Made by you", &meta(&lib, &ids, 0), &ids, false);
    let s = ui.skin;
    if let Some((k, mut n)) = st.rename.clone().filter(|x| x.0 == key) {
        ui.field(id("rename", key), rect(r.x, y, 320.0, 38.0), &mut n, "Playlist name", None);
        let done = ui.pill(id("rn-ok", 0), r.x + 330.0, y, Some(Icon::Check), "Save", true).0 || ui.inp.keys.iter().any(|x| x.0 == Key::Enter);
        if done { if let (Some(p), false) = (st.user.playlists.iter_mut().find(|p| p.id == k), n.trim().is_empty()) { p.name = n.trim().into(); } st.rename = None; ui.focus = None; st.save_soon(); } else { st.rename = Some((k, n)); }
    } else {
        let (hit, w) = ui.pill(id("rn", 0), r.x, y, None, "Rename", false);
        if hit { st.rename = Some((key, p.name.clone())); ui.focus = Some(id("rename", key)); }
        let (hit, w2) = ui.pill(id("pl-exp", 0), r.x + w + 10.0, y, Some(Icon::Save), "Export", false);
        if hit { cmd.push(WinCmd::ExportList(key)); }
        if ui.pill(id("pl-del", 0), r.x + w + w2 + 20.0, y, Some(Icon::Trash), "Delete playlist", false).0 { st.user.playlists.retain(|x| x.id != key); st.save_soon(); st.toast(format!("Deleted {}. Your music files are untouched.", p.name), false); st.go(View::Library); }
    }
    y += 58.0;
    if ids.is_empty() { ui.text(r.x, y + 10.0, "Nothing here yet. Right-click any track and choose Add to playlist.", style(Face::Text, 15.0), s.ink2); }
    y += rows(ui, st, r.x - 10.0, y, r.w + 20.0, &ids, RowOpt { number: false, album: true, list: Some(key) });
    if !p.missing.is_empty() {
        ui.text(r.x, y + 24.0, "Not in your library", TITLE, s.ink);
        ui.text(r.x, y + 54.0, "These came with the imported list. They stay here in case the music arrives later.", BODY, s.ink3);
        for (i, m) in p.missing.iter().enumerate() { let ry = y + 84.0 + i as f32 * 30.0; if ui.visible(rect(r.x, ry, r.w, 30.0)) { ui.text_in(r.x, ry, r.w, m, BODY, s.ink2); } }
    }
    ui.pop_clip();
}

pub fn search(ui: &mut Ui, st: &mut State, r: Rect, dy: f32) {
    let lib = st.lib.clone();
    let (tr, al, ar) = st.hits.clone();
    let ft = ui.foot;
    let shelves = if al.is_empty() { 0.0 } else { 320.0 } + if ar.is_empty() { 0.0 } else { 74.0 };
    let o = begin(ui, st, r, TOP + 190.0 + shelves + tr.len() as f32 * ROW + ft);
    let mut y = TOP + dy - o;
    let s = ui.skin;
    heading(ui, r.x - 3.0, y, r.w, "Search");
    let mut q = st.query.clone();
    if ui.field(id("find", 0), rect(r.x, y + 108.0, r.w.min(620.0), 46.0), &mut q, "Songs, albums, artists", Some(Icon::Search)) { st.query = q; st.search(); let k = id("page-scroll", st.view_n); ui.scroll_to(k, 0.0); }
    y += 184.0;
    if st.query.trim().is_empty() {
        section(ui, r.x, y, "Browse by genre");
        let mut g: Vec<_> = lib.genres.iter().collect(); g.sort_by_key(|x| Reverse(x.tracks.len()));
        let (mut x, mut gy) = (r.x, y + 26.0);
        for (i, g) in g.iter().take(32).enumerate() { let w = ui.t.width(&g.name, style(Face::Medium, 12.0)) + 32.0; if x + w > r.r() { x = r.x; gy += 38.0; } if ui.chip(id("genre", i as u64), x, gy, &g.name, false).0 { st.go(View::Group(0, g.key)); } x += w; }
    } else if tr.is_empty() && al.is_empty() && ar.is_empty() {
        ui.text(r.x, y, &format!("Nothing matches “{}”", st.query.trim()), TITLE, s.ink);
        ui.text(r.x, y + 34.0, "Check the spelling, or try part of the title.", style(Face::Text, 14.0), s.ink2);
    } else {
        if !ar.is_empty() { let mut x = r.x; for (i, k) in ar.iter().take(8).enumerate() { if let Some(p) = lib.artist(*k) { let w = ui.t.width(&p.name, style(Face::Medium, 13.0)) + 62.0; if x + w > r.r() { break; }
            let b = rect(x, y, w, 46.0); let q = ui.button(id("s-ar", i as u64), b); let h = ui.on(id("s-arh", i as u64), q.hover); ui.card(b, 23.0, a(s.ink, 0.05 + 0.05 * h), 0.06 * h);
            let art = if p.art != 0 { p.art } else { p.tracks.first().and_then(|t| lib.get(*t)).map(art_key).unwrap_or(0) };
            ui.art(art, rect(x + 6.0, y + 6.0, 34.0, 34.0), 17.0, 1.0); ui.text(x + 48.0, y + 14.0, &p.name, style(Face::Medium, 13.0), s.ink); if q.clicked { st.go(View::Artist(*k)); } x += w + 10.0; } } y += 74.0; }
        let als: Vec<Album> = al.iter().filter_map(|k| lib.album(*k)).cloned().collect();
        y += shelf(ui, st, r, y, "Albums", &als);
        rows(ui, st, r.x - 10.0, y, r.w + 20.0, &tr, RowOpt { number: false, album: true, list: None });
    }
    ui.pop_clip();
}
