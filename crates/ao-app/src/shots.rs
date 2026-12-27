//! `--shots <dir> [filter]`: walk every screen without a window or sound and save what it looks like.
use crate::{gfx::Gfx, state::*, ui::Ui, views};
use std::{sync::Arc, time::{Duration, Instant}};

pub fn run(dir: &str, only: Option<&str>) {
    std::fs::create_dir_all(dir).expect("output folder");
    let inst = wgpu::Instance::new(&Default::default());
    let mut ui = Ui::new(Gfx::new(&inst, None).expect("graphics"));
    let mut st = State::new(|c| ao_engine::Engine::with_backend(c, Box::new(ao_engine::output::silent::Silent)), Arc::new(|| {}));
    st.set = Settings { volume: 0.8, ..Default::default() };
    st.dsp_changed(); st.output_changed();
    // `AO_SCAN=<folder>` reads that music into the profile and stops there.
    if let Some(f) = std::env::var_os("AO_SCAN") {
        st.set.folders = vec![f.into()]; st.scan();
        while st.scanning.is_some() { st.pump(&mut ui.g); std::thread::sleep(Duration::from_millis(20)); }
        println!("SCANNED {}", st.lib.tracks.len()); st.leave(); return;
    }
    let lib = st.lib.clone();
    let track = std::env::var("AO_TRACK").unwrap_or("Am I Dreaming".into());
    let first = lib.tracks.iter().find(|t| t.title.contains(&track)).or(lib.tracks.first()).map(|t| t.id);
    let at: f64 = std::env::var("AO_AT").ok().and_then(|x| x.parse().ok()).unwrap_or(62.0);
    let mut size = (1320.0f32, 840.0f32);
    // `AO_LYRICS=<file.lrc>` stands in for the track's own words.
    let words = std::env::var("AO_LYRICS").ok().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| ao_library::lyrics::parse(&t, "test"));
    // `AO_AUDIT=1` reports what collides on every screen.
    let checked = std::env::var_os("AO_AUDIT").is_some();
    if checked { ui.audit = Some(Default::default()); }
    // Anything sampled outside a letter's own cell shows up at once on a dirty atlas.
    ui.g.atlas_dirty();
    // `AO_PHONE=<seconds>` holds the phone remote open for a browser, silently.
    if let Some(n) = std::env::var("AO_PHONE").ok().and_then(|v| v.parse::<u64>().ok()) {
        st.set.remote = true; st.link_remote();
        if let Some(r) = &st.more.remote { println!("PHONE {} {}", r.port, r.sh.pin); }
        if let Some(i) = first { let all: Vec<_> = lib.tracks.iter().map(|t| t.id).collect(); st.play(&all, all.iter().position(|x| *x == i).unwrap_or(0)); }
        let end = Instant::now() + Duration::from_secs(n);
        while Instant::now() < end { st.pump(&mut ui.g); std::thread::sleep(Duration::from_millis(30)); }
        return;
    }
    // `AO_SHARD=1/3` takes every third picture, so several runs can share the work.
    let shard: Option<(usize, usize)> = std::env::var("AO_SHARD").ok().and_then(|x| x.split_once('/').map(|(a, b)| (a.parse().unwrap_or(0), b.parse().unwrap_or(1))));
    let scroll = std::cell::Cell::new(0.0f32);
    let nth = std::cell::Cell::new(0usize);
    let mut go = |name: &str, st: &mut State, secs: f32, size: (f32, f32), mouse: (f32, f32)| {
        if only.is_some_and(|o| !o.split(',').any(|o| name.contains(o))) { scroll.set(0.0); return; }
        nth.set(nth.get() + 1);
        if shard.is_some_and(|(a, b)| nth.get() % b != a % b) { scroll.set(0.0); return; }
        ui.inp.mouse = mouse;
        let down = scroll.replace(0.0);
        let t0 = Instant::now();
        let mut last = Instant::now();
        loop {
            let dt = last.elapsed().as_secs_f32().max(0.004); last = Instant::now();
            st.pump(&mut ui.g);
            if words.is_some() { st.lyrics = words.clone(); st.lyrics_state = LyricState::Ready; }
            ui.begin(size.0, size.1, 1.5, dt);
            if down > 0.0 && t0.elapsed().as_secs_f32() > 0.2 { ui.scroll_to(crate::ui::id("page-scroll", st.view_n), down); }
            if checked { ui.audit_report(); }
            let (f, _) = views::draw(&mut ui, st);
            ui.end();
            let w = std::mem::take(&mut ui.wants); st.want_art(w);
            if t0.elapsed().as_secs_f32() > secs {
                if checked { for l in ui.audit_report() { println!("AUDIT {name}: {l}"); } }
                // The light and the visualizers follow the cover, whatever the theme.
                let off = (0..4).flat_map(|i| (0..3).map(move |c| (i, c))).map(|(i, c)| (f.pal[i][c] - st.pal.c[i][c]).abs()).fold(0.0, f32::max);
                if off > 0.12 { println!("COLOURS {name}: off by {off:.2}"); }
                ui.g.capture((size.0 * 1.5) as u32, (size.1 * 1.5) as u32, &f, &ui.dl).save(format!("{dir}/{name}.png")).expect("save"); break; }
            ui.g.frame_no += 1;
            std::thread::sleep(Duration::from_millis(12));
        }
    };
    if let Some(seed) = std::env::var("AO_FUZZ").ok().and_then(|x| x.parse::<u64>().ok()) { return fuzz(ui, st, seed); }
    let away = (-100.0, -100.0);
    if let Some(id) = first {
        let ids: Vec<u64> = std::iter::once(id).chain(lib.tracks.iter().map(|t| t.id).filter(|i| *i != id).take(30)).collect();
        st.play(&ids, 0);
        std::thread::sleep(Duration::from_millis(300));
        st.engine.seek(at);
    }
    go("01-listen", &mut st, 2.5, size, away);
    go("24-hover-card", &mut st, 1.4, size, (960.0, 793.0));
    go("24-volume", &mut st, 1.2, size, (1095.0, 784.0));
    st.menu = Some(Menu::Pick { what: crate::more::Pick::Sort(0), at: (520.0, 215.0), items: ["Title", "Artist", "Year"].iter().map(|x| x.to_string()).collect(), sel: Some(0) }); go("24-sort", &mut st, 0.8, size, (540.0, 260.0)); st.menu = None;
    st.go(View::Library); go("02-albums", &mut st, 1.6, size, (420.0, 420.0));
    st.tab = 1; go("03-tracks", &mut st, 1.2, size, (520.0, 420.0));
    st.tab = 2; go("04-artists", &mut st, 1.4, size, away);
    if let Some(id) = first { st.tab = 1; st.menu = Some(Menu::Track { id, at: (700.0, 360.0), list: None }); st.toast("Added to the queue", false); go("04-menu", &mut st, 1.0, size, (760.0, 410.0)); st.menu = None; st.toasts.clear(); }
    st.tab = 0;
    if let Some(a) = lib.albums.iter().max_by_key(|a| a.tracks.len()) { st.go(View::Album(a.key)); go("05-album", &mut st, 1.2, size, away); }
    st.query = "a".into(); st.search(); st.go(View::Search); go("06-search", &mut st, 1.2, size, away);
    st.go(View::Scope);
    for (i, m) in views::MODES.iter().enumerate() { st.set.vis = i; go(&format!("07-scope-{}-{}", i, m.to_lowercase()), &mut st, 2.2, size, away); }
    st.set.vis = 0;
    st.set.bands = preset("Warm"); st.set.eq_name = "Warm".into(); st.set.eq_on = true; st.dsp_changed();
    st.go(View::Sound);
    for (i, n) in ["eq", "output", "room", "timing"].iter().enumerate() { st.more.sound_tab = i; if i == 2 { st.set.headphones = true; st.set.speakers = 12; } go(&format!("08-sound-{n}"), &mut st, 1.4, size, away); }
    st.more.sound_tab = 0; scroll.set(4000.0); go("08-sound-eq-end", &mut st, 1.6, size, away);
    st.set.eq_on = false; st.set.headphones = false; st.dsp_changed();
    st.go(View::Settings);
    for (i, n) in views::SET_TABS.iter().enumerate() { st.more.set_tab = i; go(&format!("09-settings-{}", n.to_lowercase()), &mut st, 1.3, size, away); }
    st.more.set_tab = 3; scroll.set(4000.0); go("09-settings-connections-end", &mut st, 1.6, size, away);
    st.more.set_tab = 0;
    for (i, n) in ["genres", "years", "folders", "playlists", "map"].iter().enumerate() { st.go(View::Library); st.tab = i + 3; go(&format!("16-lib-{n}"), &mut st, 1.4, size, away); }
    st.tab = 0;
    if let Some(g) = lib.genres.iter().max_by_key(|g| g.tracks.len()) { st.go(View::Group(0, g.key)); go("16-genre", &mut st, 1.3, size, away); }
    if let Some(x) = lib.artists.iter().max_by_key(|a| a.tracks.len()) { st.go(View::Artist(x.key)); go("16-artist", &mut st, 1.3, size, away); }
    st.go(View::You); go("17-you", &mut st, 1.4, size, away);
    st.go(View::Listen); scroll.set(700.0); go("17-home-b", &mut st, 1.6, size, away); scroll.set(1120.0); go("17-home-c", &mut st, if std::env::var_os("AO_CHARTS").is_some() { 9.0 } else { 1.6 }, size, away);
    st.more.edit_home = true; go("17-home-arrange", &mut st, 1.2, size, away); st.more.edit_home = false;
    st.more.who = true; go("17-people", &mut st, 1.2, size, away); st.more.who = false;
    for (i, l) in views::LAYOUTS.iter().enumerate().skip(1) { st.set.layout = i; st.go(View::Listen); go(&format!("18-layout-{}", l.0.to_lowercase()), &mut st, 1.6, size, away); st.go(View::Library); go(&format!("18-layout-{}-lib", l.0.to_lowercase()), &mut st, 1.4, size, away); }
    st.set.layout = 0;
    for i in 0..10 { st.set.scene = i; st.go(View::Library); go(&format!("19-scene-{i}-{}", views::SCENES[i].to_lowercase().replace(' ', "-")), &mut st, 2.0, size, away); }
    st.set.scene = 0;
    st.go(View::Listen);
    st.open = true;
    for (i, n) in ["sleeve", "lyrics", "scopes", "info"].iter().enumerate() { st.set.stage = i; st.idle = 0.0; go(&format!("10-now-{n}"), &mut st, 2.4, size, away); }
    st.set.stage = 1; for (i, l) in views::lyrics::STYLES.iter().enumerate() { st.set.lyric_style = i; go(&format!("20-lyrics-{}", l.0.to_lowercase()), &mut st, 2.2, size, away); }
    st.set.lyric_style = 0;
    st.set.stage = 0; st.panel = true; go("11-queue", &mut st, 1.4, size, away);
    st.open = false; st.panel = false;
    for s in views::ui_skins() { st.set.skin = s.into(); st.go(View::Listen); go(&format!("12-skin-{s}"), &mut st, 1.6, size, away); }
    // Backdrop off: the theme's own colour, exactly.
    st.set.backdrop = false;
    for s in ["nightshift", "ivory", "phosphor"] { st.set.skin = s.into(); st.go(View::Listen); go(&format!("21-flat-{s}"), &mut st, 1.4, size, away); st.go(View::Scope); go(&format!("21-flat-{s}-scope"), &mut st, 1.4, size, away); }
    st.set.backdrop = true;
    for (i, n) in ["glass", "solid", "line"].iter().enumerate() { st.set.surface = i; st.set.skin = "nightshift".into(); st.go(View::Library); go(&format!("22-surface-{n}"), &mut st, 1.2, size, away); }
    st.set.surface = 0;
    st.set.skin = "daylight".into(); st.go(View::Sound); go("13-daylight-sound", &mut st, 1.2, size, away);
    st.open = true; go("13-daylight-now", &mut st, 1.4, size, away); st.open = false;
    st.set.skin = "nightshift".into();
    #[cfg(target_os = "macos")]
    { st.go(View::Settings); st.more.set_tab = 1; st.set.haptics.on = true; for (n, w) in [("wide", 1320.0), ("small", 960.0), ("slim", 700.0)] { go(&format!("33-haptics-{n}"), &mut st, 0.8, (w, 900.0), away); } st.set.haptics.on = false; }
    // The Quiet pill, closed, on its way open, and open. `mouse` rests on it.
    st.set.layout = 4; st.go(View::Library);
    for (n, w) in [("wide", 1320.0f32), ("mid", 960.0), ("small", 760.0)] { let on = (w / 2.0, 780.0);
        go(&format!("34-quiet-{n}-0"), &mut st, 0.8, (w, 840.0), away);
        for (i, t) in [0.05, 0.05, 0.05, 0.08, 0.1, 0.8].into_iter().enumerate() { go(&format!("34-quiet-{n}-{}", i + 1), &mut st, t, (w, 840.0), on); }
    }
    st.set.layout = 0;
    st.more.set_tab = views::SET_TABS.iter().position(|t| *t == "About").unwrap_or(0);
    for (i, y) in [0.0, 560.0, 1200.0, 2400.0].into_iter().enumerate() { st.go(View::Settings); if y > 0.0 { scroll.set(y); } go(&format!("35-about-{i}"), &mut st, 1.4, size, away); }
    // A whole trip with a music server: connect, read, download, then play with the server gone.
    if let Ok(url) = std::env::var("AO_SERVER") {
        st.set.folders = std::env::var("AO_SERVER_FOLDER").into_iter().map(Into::into).collect();
        st.go(View::Settings); st.more.set_tab = 3;
        st.more.form.url = url; st.more.form.user = "me".into(); st.more.pass = "pw".into(); st.server_connect();
        go("32-server-connect", &mut st, 3.0, (1320.0, 1500.0), away);
        let ids: Vec<_> = st.lib.albums.iter().find(|a| a.tracks.iter().any(|t| st.lib.get(*t).is_some_and(|t| t.remote()))).map(|a| a.tracks.clone()).expect("server album");
        let key = st.lib.albums[st.lib.album_of[&ids[0]]].key;
        for (n, w) in [("wide", 1320.0), ("small", 960.0)] { st.go(View::Album(key)); go(&format!("32-server-album-{n}"), &mut st, 1.0, (w, 760.0), away); }
        st.menu = Some(Menu::Track { id: ids[0], at: (700.0, 300.0), list: None }); go("32-server-menu", &mut st, 0.6, (1320.0, 760.0), away); st.menu = None;
        st.download(&ids);
        st.go(View::Settings); go("32-server-going", &mut st, 1.2, (1320.0, 1500.0), away);
        go("32-server-going-small", &mut st, 0.4, (760.0, 1500.0), away);
        go("32-server-ended", &mut st, 9.0, (1320.0, 1500.0), away);
        println!("SERVER here {} of {}, still away {}", st.more.here.len(), ids.len(), st.dl_missing(&ids).len());
        st.menu = Some(Menu::Track { id: *st.more.here.iter().next().expect("a copy"), at: (700.0, 300.0), list: None }); st.go(View::Album(key)); st.menu = Some(Menu::Track { id: *st.more.here.iter().next().unwrap(), at: (700.0, 300.0), list: None });
        go("32-server-here", &mut st, 0.6, (1320.0, 760.0), away); st.menu = None;
        let _ = std::fs::write(std::env::var("AO_SERVER_OFF").unwrap_or_default(), "off");
        let t = *st.more.here.iter().next().unwrap(); st.play(&[t], 0);
        go("32-server-offline", &mut st, 2.5, (1320.0, 760.0), away);
        println!("SERVER offline {:?} {:?}", st.engine.now().state, st.engine.now().secs);
        let n = st.lib.tracks.len(); st.server_drop(0); go("32-server-dropped", &mut st, 3.0, (1320.0, 760.0), away);
        println!("SERVER tracks {n} -> {}, copies kept {}", st.lib.tracks.len(), st.lib.tracks.iter().filter(|t| t.path.starts_with(st.dl_dir())).count());
    }
    size = (960.0, 620.0);
    st.go(View::Listen); go("14-small-listen", &mut st, 1.2, size, away);
    st.go(View::Library); go("14-small-library", &mut st, 1.2, size, away);
    st.go(View::Sound); go("14-small-sound", &mut st, 1.2, size, away);
    st.open = true; go("14-small-now", &mut st, 1.4, size, away); st.open = false;
    size = (1920.0, 1080.0);
    st.go(View::Listen); go("15-large-listen", &mut st, 1.4, size, away);
    st.open = true; go("15-large-now", &mut st, 1.6, size, away);
    st.open = false;
    // Every page in every layout, at the smallest window and a common one.
    if let Some(a) = lib.albums.iter().max_by_key(|a| a.tracks.len()) {
        let ar = lib.artists.iter().max_by_key(|a| a.tracks.len()).map(|a| a.key).unwrap_or(0);
        for (z, sz) in [("s", (940.0, 600.0)), ("m", (1280.0, 800.0))] { for (i, l) in views::LAYOUTS.iter().enumerate() {
            st.set.layout = i;
            for (n, v) in [("listen", View::Listen), ("library", View::Library), ("search", View::Search), ("scopes", View::Scope), ("sound", View::Sound), ("you", View::You), ("settings", View::Settings), ("album", View::Album(a.key)), ("artist", View::Artist(ar))] {
                st.go(v); go(&format!("30-{}-{n}-{z}", l.0.to_lowercase()), &mut st, 1.0, sz, away);
            }
            st.panel = true; st.go(View::Library); go(&format!("30-{}-queue-{z}", l.0.to_lowercase()), &mut st, 1.2, sz, away); st.panel = false;
        } }
        // Whole pages at once, so nothing hides below the fold. Studio leaves a page the least width.
        for (z, i, sz) in [("rail", 0usize, (940.0, 2300.0)), ("studio", 3, (940.0, 2600.0)), ("wide", 0, (1700.0, 2000.0))] {
            st.set.layout = i;
            for (n, t) in views::SET_TABS.iter().enumerate() { st.go(View::Settings); st.more.set_tab = n; go(&format!("31-{z}-set-{}", t.to_lowercase()), &mut st, 0.9, sz, away); }
            st.more.set_tab = 0;
            st.set.headphones = true; st.set.speakers = 12;
            for n in 0..4 { st.go(View::Sound); st.more.sound_tab = n; go(&format!("31-{z}-sound-{n}"), &mut st, 0.9, sz, away); }
            st.more.sound_tab = 0; st.set.headphones = false;
            for n in 0..8 { st.go(View::Library); st.tab = n; go(&format!("31-{z}-lib-{n}"), &mut st, 0.9, sz, away); }
            st.tab = 0;
            for (n, v) in [("listen", View::Listen), ("search", View::Search), ("you", View::You), ("album", View::Album(a.key)), ("artist", View::Artist(ar))] { st.go(v); go(&format!("31-{z}-{n}"), &mut st, 0.9, sz, away); }
            st.go(View::Listen); st.more.edit_home = true; go(&format!("31-{z}-arrange"), &mut st, 0.9, sz, away); st.more.edit_home = false;
            st.more.who = true; go(&format!("31-{z}-people"), &mut st, 0.9, sz, away); st.more.who = false;
        }
        st.set.layout = 0;
    }
    // The capsule, closed and open, over a plain ground.
    let mut ctx = crate::ui::Ctx::default();
    for (n, notch, at) in [("float", views::mini::Notch::default(), (-100.0, -100.0)), ("float-open", Default::default(), (200.0, 60.0)), ("notch", views::mini::Notch { on: true, w: 180.0, h: 32.0 }, (-100.0, -100.0)), ("notch-open", views::mini::Notch { on: true, w: 180.0, h: 32.0 }, (200.0, 60.0))] {
        if only.is_some_and(|o| !o.split(',').any(|o| "23-mini".contains(o))) || shard.is_some_and(|x| x.0 != 0) { continue; }
        let (a, b) = views::mini::sizes(notch); let z = if at.0 > 0.0 { b } else { a }; let z = if notch.on { z } else { (z.0 + 20.0, z.1 + 20.0) };
        ui.swap(&mut ctx);
        let mut last = Instant::now(); let t0 = Instant::now();
        loop {
            let dt = last.elapsed().as_secs_f32().max(0.004); last = Instant::now();
            st.pump(&mut ui.g); ui.inp.mouse = at; st.listen.update(&st.engine, &ui.g, dt);
            ui.begin(z.0, z.1, 2.0, dt);
            let (f, _, _) = views::mini::draw(&mut ui, &mut st, notch, true, Default::default());
            ui.end(); let w = std::mem::take(&mut ui.wants); st.want_art(w);
            if t0.elapsed().as_secs_f32() > 1.4 { ui.g.capture_bare((z.0 * 2.0) as u32, (z.1 * 2.0) as u32, &f, &ui.dl).save(format!("{dir}/23-mini-{n}.png")).expect("save"); break; }
            ui.g.frame_no += 1; std::thread::sleep(Duration::from_millis(12));
        }
        ui.swap(&mut ctx);
    }
}

/// Random hands on every control for forty seconds. Finds crashes and drawings that go wrong.
fn fuzz(mut ui: Ui, mut st: State, seed: u64) {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut rnd = move |n: u64| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x % n };
    let ids: Vec<u64> = st.lib.tracks.iter().map(|t| t.id).collect();
    st.play(&ids, 0);
    let (mut size, t0, mut n, mut bad) = ((1320.0f32, 840.0f32), Instant::now(), 0u64, 0u64);
    while t0.elapsed().as_secs() < 40 {
        n += 1;
        if n % 400 == 0 { size = [(1320.0, 840.0), (960.0, 620.0), (1920.0, 1080.0), (820.0, 560.0)][rnd(4) as usize]; }
        if n % 90 == 0 { match rnd(11) { 0 => st.go(View::Listen), 1 => st.go(View::Library), 2 => st.go(View::Search), 3 => st.go(View::Scope), 4 | 5 => st.go(View::Sound), 6 | 7 => st.go(View::Settings), 8 => st.go(View::You), 9 => st.open = !st.open, _ => { st.tab = rnd(8) as usize; st.go(View::Library); } } }
        let i = &mut ui.inp;
        match rnd(12) {
            0..=2 => { i.mouse = (rnd(size.0 as u64) as f32, rnd(size.1 as u64) as f32); i.down = true; i.pressed = true; i.double = rnd(6) == 0; }
            3..=5 => { if i.down { i.down = false; i.released = true; } }
            6 | 7 => i.mouse = (rnd(size.0 as u64) as f32, rnd(size.1 as u64) as f32),
            8 => i.scroll.1 = rnd(600) as f32 - 300.0,
            9 => { i.text.push(['a', '7', '-', '.', 'é', '愛'][rnd(6) as usize]); }
            10 => i.keys.push((if rnd(2) == 0 { crate::ui::Key::Enter } else { crate::ui::Key::Back }, false)),
            _ => i.right = rnd(3) == 0,
        }
        st.pump(&mut ui.g);
        ui.begin(size.0, size.1, 1.0, 0.016);
        let (f, _) = views::draw(&mut ui, &mut st);
        ui.end();
        let w = std::mem::take(&mut ui.wants); st.want_art(w);
        let v: &[f32] = bytemuck::cast_slice(bytemuck::bytes_of(&f));
        if v.iter().any(|x| !x.is_finite()) || ui.dl.inst.iter().any(|q| bytemuck::cast_slice::<u8, u32>(bytemuck::bytes_of(q)).iter().take(4).any(|b| !f32::from_bits(*b).is_finite())) { bad += 1; if bad < 3 { println!("NOT FINITE at {n} in {:?}, open {} stage {} style {} vis {} size {:?} frame {:?}", st.view, st.open, st.set.stage, st.set.lyric_style, st.set.vis, size, f.audio.iter().chain(&f.misc).chain(&f.amb).chain(&f.opt).chain(&f.mask).chain(&f.mask2).chain(f.pal.iter().flatten()).chain(&f.bg).collect::<Vec<_>>()); if let Some((i, q)) = ui.dl.inst.iter().enumerate().find(|(_, q)| !bytemuck::cast_slice::<u8, f32>(&bytemuck::bytes_of(*q)[..16]).iter().all(|v| v.is_finite())) { println!("  first bad inst {i}/{} {:?}", ui.dl.inst.len(), bytemuck::cast_slice::<u8, f32>(&bytemuck::bytes_of(q)[..32])); } } }
        if n % 25 == 0 { let _ = ui.g.capture(size.0 as u32, size.1 as u32, &f, &ui.dl); }
        ui.g.frame_no += 1;
    }
    println!("fuzz {seed}: {n} frames, {bad} bad");
}
