//! Application state and everything that changes it. No drawing here.
use crate::{listen::Listen, player::{Entry, Queue, Repeat}};
use ao_dsp::eq::{self, Band, BandKind, MAX_BANDS};
use ao_engine::{DspSettings, Engine, EngineConfig, Event, Head, Normalization, OutputMode, PlayState, ReplayGain, Space, Status, TrackSpec};
use ao_library::{analyze::{self, Analysis}, art::{self, Palette}, lyrics::{self, Lyrics}, scan, store::{self, UserData}, Library, Playlist, Track, TrackId};
use crossbeam_channel::{unbounded, Receiver, Sender};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, HashMap, HashSet}, path::PathBuf, sync::{atomic::{AtomicU64, Ordering::*}, Arc}, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BandSet { pub on: bool, pub kind: u8, pub freq: f64, pub gain: f64, pub q: f64, /** 0 both, 1 left, 2 right, 3 mid, 4 side */ #[serde(default)] pub ch: u8 }
impl BandSet {
    pub fn band(&self) -> Band { Band { on: self.on, kind: KINDS[self.kind as usize % KINDS.len()].0, freq: self.freq, gain_db: self.gain, q: self.q, ch: [eq::Ch::Both, eq::Ch::Left, eq::Ch::Right, eq::Ch::Mid, eq::Ch::Side][self.ch as usize % 5] } }
}
pub const CHANNELS: [&str; 5] = ["Both", "Left", "Right", "Mid", "Side"];
pub const KINDS: [(BandKind, &str); 7] = [(BandKind::Peak, "Peak"), (BandKind::LowShelf, "Low shelf"), (BandKind::HighShelf, "High shelf"), (BandKind::LowPass, "Low pass"), (BandKind::HighPass, "High pass"), (BandKind::Notch, "Notch"), (BandKind::BandPass, "Band pass")];

pub fn preset(name: &str) -> Vec<BandSet> {
    let p = |f, g, q| BandSet { on: true, kind: 0, freq: f, gain: g, q, ch: 0 };
    let ls = |f, g| BandSet { on: true, kind: 1, freq: f, gain: g, q: 0.7, ch: 0 };
    let hs = |f, g| BandSet { on: true, kind: 2, freq: f, gain: g, q: 0.7, ch: 0 };
    match name {
        "Warm" => vec![ls(110.0, 3.0), p(300.0, 1.0, 0.8), p(3200.0, -1.5, 0.9), hs(9000.0, -2.0)],
        "Bass" => vec![ls(80.0, 5.5), p(160.0, 1.0, 1.0), p(320.0, -1.5, 0.9)],
        "Vocal" => vec![ls(120.0, -2.0), p(350.0, -1.5, 1.0), p(2400.0, 2.5, 0.8), p(5200.0, 1.2, 1.2)],
        "Air" => vec![p(250.0, -1.0, 0.8), p(4000.0, 0.8, 0.9), hs(10500.0, 3.5)],
        "Late night" => vec![ls(90.0, 3.5), p(2800.0, 1.0, 0.7), hs(8000.0, 1.5)],
        _ => vec![ls(60.0, 0.0), p(150.0, 0.0, 1.0), p(400.0, 0.0, 1.0), p(1000.0, 0.0, 1.0), p(2500.0, 0.0, 1.0), p(6000.0, 0.0, 1.0), hs(12000.0, 0.0)],
    }
}
pub const PRESETS: [&str; 6] = ["Flat", "Warm", "Bass", "Vocal", "Air", "Late night"];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folders: Vec<PathBuf>, pub skin: String, pub room: f32, pub reduce_motion: bool, pub lyrics_online: bool,
    pub volume: f32, pub mode: u8, pub device: Option<String>, pub normalization: u8, pub dop: bool,
    pub eq_on: bool, pub eq_name: String, pub bands: Vec<BandSet>, pub headroom: bool, pub crossfeed: f32,
    pub vis: usize, pub stage: usize, pub shuffle: bool, pub repeat: Repeat, pub window: (f32, f32),
    // Equalizer
    pub preamp: f64, pub my_presets: Vec<(String, f64, Vec<BandSet>)>,
    // Space, timing and level
    pub headphones: bool, pub upmix: u8, pub direct: bool, pub speakers: u8, pub room_size: f32, pub distance: f32, pub front: f32, pub lfe: f32, pub no_sub: bool, pub head: u8, pub sofa: Option<PathBuf>,
    pub lag: i32, pub lag_auto: bool, pub fade_ms: u32, pub gain_offset: f32,
    // Look
    pub scene: usize, pub backdrop: bool, pub focus: u8, pub sens: f32, pub accent_from: u8, pub accent: [f32; 3], pub cover_mode: u8, pub ui_scale: f32, pub header_tint: bool, pub layout: usize, pub surface: usize, pub lyric_style: usize, pub lyric_size: f32, pub ruby: bool, pub translate: bool,
    // Library and home
    pub home: Vec<(String, bool)>, pub sort: [usize; 2], pub desc: [bool; 2], pub charts: bool, pub country: String, pub auto_lyrics: bool, pub auto_art: bool,
    pub keys: BTreeMap<String, String>,
    // Mini player and connections
    pub mini_at: Option<(f64, f64)>, pub mini_auto: bool, pub notch: bool, pub mini_vis: bool, pub remote: bool, pub repo: String, pub check_updates: bool, pub presence: ao_net::discord::Presence,
    #[cfg(target_os = "macos")]
    pub haptics: crate::haptics::Feel,
    /// Downloads from the listener's own server: where to, and the largest single file in MB (0 for any).
    pub dl_dir: Option<PathBuf>, pub dl_max: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { folders: vec![], skin: "nightshift".into(), room: 0.7, reduce_motion: false, lyrics_online: false, volume: 1.0, mode: if cfg!(target_os = "macos") { 1 } else { 0 }, device: None, normalization: 0, dop: false,
            eq_on: false, eq_name: "Flat".into(), bands: preset("Flat"), headroom: true, crossfeed: 0.0, vis: 0, stage: 0, shuffle: false, repeat: Repeat::Off, window: (1320.0, 840.0),
            preamp: 0.0, my_presets: vec![], headphones: false, upmix: 0, direct: true, speakers: 0, room_size: 0.35, distance: 2.0, front: 30.0, lfe: 0.0, no_sub: false, head: 1, sofa: None, lag: 0, lag_auto: true, fade_ms: 120, gain_offset: 0.0,
            scene: 0, backdrop: true, focus: 0, sens: 1.0, accent_from: 0, accent: [0.78, 0.94, 0.29], cover_mode: 0, ui_scale: 1.0, header_tint: false, layout: 0, surface: 0, lyric_style: 0, lyric_size: 1.0, ruby: true, translate: true,
            home: vec![], sort: [0, 0], desc: [false; 2], charts: true, country: "us".into(), auto_lyrics: true, auto_art: false, keys: BTreeMap::new(),
            mini_at: None, mini_auto: false, notch: false, mini_vis: true, remote: false, repo: option_env!("AO_REPO").unwrap_or("").into(), check_updates: true, presence: Default::default(), #[cfg(target_os = "macos")] haptics: Default::default(), dl_dir: None, dl_max: 2000 }
    }
}
impl Settings {
    pub fn engine(&self) -> EngineConfig {
        EngineConfig { device: self.device.clone(), mode: match self.mode { 2 => OutputMode::Exclusive, 1 if cfg!(target_os = "macos") => OutputMode::MatchRate, _ => OutputMode::Shared },
            normalization: match self.normalization { 1 => Normalization::Track, 2 => Normalization::Album, _ => Normalization::Off }, dop: self.dop, gain_offset: self.gain_offset as f64, fade_ms: self.fade_ms, space: self.space() }
    }
    pub fn space(&self) -> Space {
        Space { headphones: self.headphones, upmix: self.upmix, direct: self.direct, speakers: self.speakers, room: self.room_size, distance: self.distance, front: self.front, lfe: self.lfe, no_sub: self.no_sub,
            head: match (self.head, &self.sofa) { (3, Some(p)) => Head::Sofa(p.clone()), (0, _) => Head::Model(0.0800), (2, _) => Head::Model(0.0950), _ => Head::Model(0.0875) } }
    }
    pub fn eq_bands(&self) -> Vec<Band> { self.bands.iter().map(|b| b.band()).collect() }
    pub fn dsp(&self) -> DspSettings {
        let mut d = DspSettings { eq_on: self.eq_on, crossfeed: self.crossfeed as f64, band_count: self.bands.len().min(MAX_BANDS), ..Default::default() };
        for (t, b) in d.bands.iter_mut().zip(self.eq_bands()) { *t = b; }
        // Make room for the highest boost so the EQ itself can never clip; the listener's own preamp comes on top.
        d.user_preamp = self.preamp.abs() > 1e-6;
        d.preamp_db = self.preamp - if self.headroom { (eq::peak_boost_db(&d.bands[..d.band_count], 48000.0) + self.preamp).max(0.0) } else { 0.0 };
        d
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum View { Listen, Library, Album(u64), Artist(u64), Playlist(u64), Group(u8, u64), Search, Scope, Sound, You, Settings }

pub enum Job { Thumb(u64, Option<PathBuf>), Hero(u64, Option<PathBuf>), Lyrics(Track, bool), Wave(Track) }
pub enum Done {
    Thumb(u64, Option<RgbaImage>), Hero(u64, Option<(RgbaImage, Palette)>), Lyrics(TrackId, bool, Result<Option<Lyrics>, String>), Wave(TrackId, Option<Analysis>),
    Scan(Vec<Track>), Folder(PathBuf), EqFile(String, String), Net(crate::more::Net),
}

pub struct Toast { pub text: String, pub at: Instant, pub bad: bool }
#[derive(Clone)]
pub enum Menu { Track { id: TrackId, at: (f32, f32), list: Option<u64> }, Lists { id: TrackId, at: (f32, f32) }, /** a list of choices opened by a control */ Pick { what: crate::more::Pick, at: (f32, f32), items: Vec<String>, sel: Option<usize> } }

pub struct State {
    pub engine: Engine, pub lib: Arc<Library>, pub user: UserData, pub set: Settings, pub queue: Queue, pub listen: Listen, pub status: Status,
    pub view: View, pub stack: Vec<View>, pub view_n: u64, pub tab: usize, pub filter: usize, pub query: String, pub hits: (Vec<TrackId>, Vec<u64>, Vec<u64>),
    pub now: Option<TrackId>, pub open: bool, pub panel: bool, pub menu: Option<Menu>, pub toasts: Vec<Toast>, pub rename: Option<(u64, String)>,
    pub hero_key: u64, pub hero_slot: usize, pub pal: Palette, pub lyrics: Option<Lyrics>, pub lyrics_state: LyricState, pub waves: HashMap<TrackId, Arc<Analysis>>,
    pub shown: ((usize, u64, usize, usize), std::rc::Rc<Vec<TrackId>>, std::rc::Rc<Vec<usize>>), pub hand: (f32, f32),
    pub drift: std::cell::Cell<f32>, pub idle: f32,
    pub scanning: Option<Arc<scan::Progress>>, pub band: Option<usize>, pub muted: Option<f32>, pub more: crate::more::More,
    fast: Sender<Job>, slow: Sender<Job>, pub done_tx: Sender<Done>, pub done: Receiver<Done>, asked: HashSet<u64>, dirty: Option<Instant>, pub status_at: Instant, pub wake: Arc<dyn Fn() + Send + Sync>, want_wave: Arc<AtomicU64>, fails: u32, saved_pos: Instant, pub pass: u64,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LyricState { Loading, Ready, None, Failed }

pub fn art_key(t: &Track) -> u64 { if t.art != 0 { t.art } else { art::GENERATED | (ao_library::hash(&t.album) >> 1) } }

impl State {
    pub fn new(engine: impl FnOnce(EngineConfig) -> Engine, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let profiles = crate::more::Profiles::load();
        let set: Settings = store::load("settings.json");
        let user: UserData = store::load("user.json");
        let lib = Arc::new(Library::build(store::load("library.json")));
        let (fast, frx) = unbounded(); let (slow, srx) = unbounded(); let (done_tx, done) = unbounded();
        let want_wave = Arc::new(AtomicU64::new(0));
        for (rx, n) in [(frx, 2), (srx, 1)] { for i in 0..n {
            let (rx, tx, wake, want): (Receiver<Job>, _, _, _) = (rx.clone(), done_tx.clone(), wake.clone(), want_wave.clone());
            std::thread::Builder::new().name(format!("ao-job-{i}")).spawn(move || for j in rx { let _ = tx.send(run(j, &want)); wake(); }).expect("worker");
        } }
        let engine = engine(set.engine());
        engine.set_volume(taper(set.volume));
        engine.set_dsp(set.dsp());
        let mut s = State { engine, lib, user, queue: { let mut q = Queue::default(); q.shuffle = set.shuffle; q.repeat = set.repeat; q }, set, listen: Listen::new(), status: Status::default(), view: View::Listen, stack: vec![], view_n: 0, tab: 0, filter: 0, query: String::new(), hits: Default::default(),
            now: None, open: false, panel: false, menu: None, toasts: vec![], rename: None, hero_key: 0, hero_slot: 0, pal: Palette::default(), lyrics: None, lyrics_state: LyricState::None, waves: HashMap::new(), shown: ((9, 0, 0, 0), Default::default(), Default::default()), hand: (0.0, 0.0), drift: Default::default(), idle: 0.0, scanning: None, band: None, muted: None, more: crate::more::More::new(profiles),
            fast, slow, done_tx, done, asked: HashSet::new(), dirty: None, status_at: Instant::now(), wake, want_wave, fails: 0, saved_pos: Instant::now(), pass: 1 };
        s.resume_session();
        s.begin_links();
        s
    }
    /// Pick up where the last session stopped, paused.
    pub fn resume_session(&mut self) {
        let s = self;
        let ids: Vec<TrackId> = s.user.queue.iter().copied().filter(|i| s.lib.get(*i).is_some()).collect();
        if !ids.is_empty() && ids.len() == s.user.queue.len() {
            let sh = std::mem::take(&mut s.queue.shuffle);
            s.queue.set(&ids, s.user.at);
            s.queue.shuffle = sh;
            if let Some(e) = s.queue.current() { if let Some(sp) = s.spec(e, 1) { s.engine.cue(sp, s.user.secs); } s.arrive(e.id); s.send_next(); }
        }
    }

    pub fn toast(&mut self, t: impl Into<String>, bad: bool) { let text = t.into(); self.toasts.retain(|x| x.text != text); self.toasts.push(Toast { text, at: Instant::now(), bad }); if self.toasts.len() > 3 { self.toasts.remove(0); } }
    pub fn save_soon(&mut self) { self.dirty.get_or_insert_with(Instant::now); }
    pub fn save(&mut self) {
        self.dirty = None;
        if self.more.shots { return; }
        self.user.queue = self.queue.items.iter().map(|e| e.id).collect();
        self.user.at = self.queue.at;
        self.user.secs = self.clock().secs;
        self.set.shuffle = self.queue.shuffle; self.set.repeat = self.queue.repeat;
        store::save("settings.json", &self.set);
        store::save("user.json", &self.user);
    }

    // ---- transport
    /// `pass` makes every play of an entry distinct, so repeat-one is a new track to the engine.
    pub fn spec(&self, e: Entry, pass: u64) -> Option<TrackSpec> {
        let t = self.lib.get(e.id)?;
        let a = self.waves.get(&t.id).cloned().or_else(|| if self.set.normalization > 0 { analyze::cached(&t.path, t.size).map(Arc::new) } else { None });
        let gain = ReplayGain { track_gain: t.rg_track.or(a.as_ref().and_then(|a| a.gain_db())), track_peak: t.rg_track_peak.or(a.as_ref().map(|a| a.peak)), album_gain: t.rg_album.or_else(|| self.album_gain(t.id)), album_peak: t.rg_album_peak };
        Some(TrackSpec { token: e.token | pass << 48, path: ao_net::download::local(&t.path).unwrap_or_else(|| t.path.clone()), gain })
    }
    pub fn play(&mut self, ids: &[TrackId], at: usize) { if ids.is_empty() { return; } self.queue.set(ids, at); self.fails = 0; self.start(); }
    pub fn shuffle_all(&mut self, ids: &[TrackId]) {
        if ids.is_empty() { return; }
        self.queue.shuffle = true;
        let n = Instant::now().elapsed().as_nanos() as usize ^ std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize).unwrap_or(0);
        self.play(ids, n % ids.len());
    }
    pub fn start(&mut self) {
        let Some(e) = self.queue.current() else { return };
        self.heard_done(); self.more.probe = None;
        self.pass += 1;
        if let Some(s) = self.spec(e, self.pass) { self.engine.play(s, 0.0); self.arrive(e.id); }
        self.send_next();
        self.save_soon();
    }
    pub fn send_next(&mut self) {
        if self.more.probe.is_some() { return; }
        let n = self.queue.upcoming().filter(|_| self.more.sleep != Some(crate::more::Sleep::Track)).and_then(|e| self.spec(e, self.pass + 1));
        self.engine.set_next(n);
    }
    pub fn jump(&mut self, i: usize) { if i < self.queue.items.len() { self.queue.at = i; self.start(); } }
    pub fn next(&mut self) { if self.queue.skip(1).is_some() { self.start(); } else { self.engine.stop(); } }
    pub fn prev(&mut self) { if self.clock().secs > 3.5 { self.engine.seek(0.0); } else if self.queue.skip(-1).is_some() { self.start(); } }
    pub fn toggle(&mut self) {
        if self.more.probe.is_some() { self.probe_end(true); return; }
        match self.engine.now().state {
            PlayState::Playing => { self.engine.pause(); self.save_soon(); }
            PlayState::Paused => self.engine.resume(),
            PlayState::Stopped => if self.queue.items.is_empty() { let ids: Vec<_> = self.lib.tracks.iter().map(|t| t.id).collect(); self.shuffle_all(&ids); } else { self.start(); },
        }
    }
    pub fn playing(&self) -> bool { self.engine.now().state == PlayState::Playing }
    pub fn volume(&mut self, v: f32) { self.set.volume = v; self.muted = None; self.engine.set_volume(taper(v)); self.save_soon(); }
    pub fn mute(&mut self) { match self.muted.take() { Some(v) => self.volume(v), None => { let v = self.set.volume; self.volume(0.0); self.muted = Some(v); } } }
    pub fn set_shuffle(&mut self) { let on = !self.queue.shuffle; self.queue.set_shuffle(on); self.send_next(); self.save_soon(); }
    pub fn cycle_repeat(&mut self) { self.queue.repeat = match self.queue.repeat { Repeat::Off => Repeat::All, Repeat::All => Repeat::One, Repeat::One => Repeat::Off }; self.send_next(); self.save_soon(); }
    pub fn dsp_changed(&mut self) { self.engine.set_dsp(self.set.dsp()); self.save_soon(); self.status_at = Instant::now() - std::time::Duration::from_secs(1); }
    pub fn output_changed(&mut self) { self.engine.configure(self.set.engine()); if self.set.normalization > 0 { self.send_next(); } self.save_soon(); }

    /// A track became current: load what the interface shows for it.
    pub fn arrive(&mut self, id: TrackId) {
        let Some(t) = self.lib.get(id).cloned() else { return };
        if self.now == Some(id) && self.lyrics_state != LyricState::Failed { return; }
        self.now = Some(id);
        self.user.recent.retain(|x| *x != id); self.user.recent.insert(0, id); self.user.recent.truncate(60);
        self.lyrics = None; self.lyrics_state = LyricState::Loading; self.more.lyric_retry = None;
        self.hero(art_key(&t));
        let _ = self.fast.send(Job::Lyrics(t.clone(), false));
        self.want_wave.store(id, Relaxed);
        if !self.waves.contains_key(&id) { if let Some(t) = here(t) { let _ = self.slow.send(Job::Wave(t)); } }
    }
    pub fn find_lyrics(&mut self) { if let Some(t) = self.now.and_then(|i| self.lib.get(i)).cloned() { self.lyrics_state = LyricState::Loading; let (tx, wake, w) = (self.done_tx.clone(), self.wake.clone(), self.want_wave.clone()); std::thread::spawn(move || { let _ = tx.send(run(Job::Lyrics(t, true), &w)); wake(); }); } }

    // ---- library
    pub fn scan(&mut self) {
        if self.scanning.is_some() || self.set.folders.is_empty() { return; }
        let p = Arc::new(scan::Progress::default());
        self.scanning = Some(p.clone());
        let (f, old, tx, wake) = (self.set.folders.clone(), self.lib.tracks.clone(), self.done_tx.clone(), self.wake.clone());
        std::thread::spawn(move || { let _ = tx.send(Done::Scan(scan::scan(&f, old, &p))); wake(); });
    }
    pub fn add_folder(&mut self, p: PathBuf) { if !self.set.folders.contains(&p) { self.set.folders.push(p); self.save_soon(); self.scan(); } }
    pub fn go(&mut self, v: View) { if v != self.view { let old = std::mem::replace(&mut self.view, v); if matches!(self.view, View::Album(_) | View::Artist(_) | View::Playlist(_) | View::Group(..)) { self.stack.push(old); } else { self.stack.clear(); } self.view_n += 1; } self.open = false; self.menu = None; }
    pub fn back(&mut self) { if let Some(v) = self.stack.pop() { self.view = v; self.view_n += 1; } }
    pub fn liked(&self, id: TrackId) -> bool { self.user.favourites.contains(&id) }
    pub fn like(&mut self, id: TrackId) { if self.liked(id) { self.user.favourites.retain(|x| *x != id); } else { self.user.favourites.insert(0, id); } self.save_soon(); }
    pub fn new_playlist(&mut self, first: Option<TrackId>) -> u64 {
        let id = self.user.playlists.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        self.user.playlists.push(Playlist { id, name: format!("Playlist {id}"), tracks: first.into_iter().collect(), missing: vec![] });
        self.save_soon();
        id
    }
    pub fn search(&mut self) { self.hits = self.lib.search(&self.query); }

    pub fn hero(&self, k: u64) { let _ = self.fast.send(Job::Hero(k, self.art_from(k))); }
    /// A file that carries this cover, in case the cache has lost it.
    fn art_from(&self, k: u64) -> Option<PathBuf> { if k & art::GENERATED != 0 { return None; } self.lib.tracks.iter().find(|t| t.art == k && !t.remote()).map(|t| t.path.clone()) }
    pub fn want_art(&mut self, keys: impl IntoIterator<Item = u64>) { for k in keys { if self.asked.insert(k) { let _ = self.fast.send(Job::Thumb(k, self.art_from(k))); } } }

    /// Drain everything that happened since the last frame.
    pub fn pump(&mut self, g: &mut crate::gfx::Gfx) -> bool {
        let mut any = false;
        any |= self.tick();
        while let Ok(e) = self.engine.events.try_recv() {
            any = true;
            if self.more.probe.is_some() { match e { Event::Finished => { self.probe_end(false); continue; } Event::Started(_) => continue, Event::Failed { error, .. } => { self.toast(error, true); self.probe_end(false); continue; } _ => {} } }
            match e {
                Event::Started(tok) => {
                    self.pass = tok >> 48;
                    self.queue.arrived(tok & ((1 << 48) - 1));
                    self.fails = 0;
                    if let Some(e) = self.queue.current() { if self.now != Some(e.id) || self.more.heard > 5.0 { self.heard_done(); } self.arrive(e.id); self.scrobble_now(); }
                    self.send_next();
                    self.save_soon();
                }
                Event::Finished => { self.heard_done(); if self.more.sleep.take() == Some(crate::more::Sleep::Track) { if self.queue.skip(1).is_some() { if let Some(sp) = self.queue.current().and_then(|e| self.spec(e, self.pass + 1)) { self.pass += 1; self.engine.cue(sp, 0.0); } if let Some(e) = self.queue.current() { self.arrive(e.id); } self.send_next(); } self.toast("Good night", false); } self.save_soon(); }
                Event::Failed { error, token } => {
                    // A bad upcoming track is dropped quietly; only a bad current one moves the queue.
                    let bad = token & ((1 << 48) - 1);
                    if self.queue.current().map(|e| e.token) != Some(bad) { if let Some(i) = self.queue.items.iter().position(|e| e.token == bad) { self.queue.remove(i); self.send_next(); self.toast(format!("Skipped a track: {error}"), true); } continue; }
                    self.toast(format!("Skipped a track: {error}"), true);
                    self.fails += 1;
                    if self.fails < 5 && self.queue.skip(1).is_some() { self.start(); }
                }
                Event::OutputError(e) | Event::OutputLost(e) => self.toast(e, true),
            }
        }
        while let Ok(d) = self.done.try_recv() {
            any = true;
            match d {
                Done::Thumb(k, i) => { self.asked.remove(&k); if let Some(i) = i { g.thumb_put(k, &i); } else { self.asked.insert(k); } }
                Done::Hero(k, r) => if let (Some((i, p)), true) = (r, self.now.and_then(|n| self.lib.get(n)).map(art_key) == Some(k)) {
                    if k != self.hero_key { self.hero_slot = if self.hero_key == 0 { 0 } else { 1 - self.hero_slot }; g.hero_put(self.hero_slot, &i); if self.hero_key == 0 { g.hero_put(1, &i); } self.hero_key = k; self.pal = p; }
                },
                Done::Lyrics(id, online, r) => if self.now == Some(id) {
                    match r {
                        Ok(Some(l)) => { self.lyrics = Some(l); self.lyrics_state = LyricState::Ready; }
                        Ok(None) if !online && self.set.auto_lyrics && !self.more.shots => self.find_lyrics(),
                        Ok(None) => self.lyrics_state = LyricState::None,
                        Err(_) => { self.lyrics_state = LyricState::Failed; self.more.lyric_retry = Some(Instant::now()); }
                    }
                },
                Done::Wave(id, a) => if let Some(a) = a { self.waves.insert(id, Arc::new(a)); },
                Done::Net(n) => self.net(n),
                Done::Scan(mut t) => {
                    // Server music lives beside the folders and is refreshed on its own.
                    t.extend(self.lib.tracks.iter().filter(|t| t.remote()).cloned());
                    t.sort_by_key(|t| t.id); t.dedup_by_key(|t| t.id);
                    let mut t = ao_net::download::once(t);
                    t.sort_by_key(|t| t.id);
                    let before = self.lib.tracks.len();
                    self.scanning = None;
                    let sig = |v: &[Track]| { let mut s: Vec<_> = v.iter().map(|t| (t.id, t.size, t.mtime)).collect(); s.sort_unstable(); s };
                    if sig(&t) == sig(&self.lib.tracks) { self.after_scan(); continue; }
                    store::save("library.json", &t);
                    self.lib = Arc::new(Library::build(t));
                    self.scanning = None;
                    self.view_n += 1;
                    if self.lib.tracks.len() != before { self.toast(format!("{} tracks in your library", self.lib.tracks.len()), false); }
                    if !self.query.is_empty() { self.search(); }
                    self.after_scan();
                }
                Done::Folder(p) => self.add_folder(p),
                Done::EqFile(name, text) => match eq::parse_autoeq(&text) {
                    Some((pre, b)) => {
                        self.set.preamp = 0.0; if !self.set.headroom { self.set.preamp = pre; }
                        self.set.bands = b.iter().map(|b| BandSet { on: b.on, kind: KINDS.iter().position(|k| k.0 == b.kind).unwrap_or(0) as u8, freq: b.freq, gain: b.gain_db, q: b.q, ch: [eq::Ch::Both, eq::Ch::Left, eq::Ch::Right, eq::Ch::Mid, eq::Ch::Side].iter().position(|c| *c == b.ch).unwrap_or(0) as u8 }).collect();
                        self.set.eq_name = name; self.set.eq_on = true; self.band = None; self.dsp_changed();
                    }
                    None => self.toast("That file has no parametric EQ filters in it", true),
                },
            }
        }
        if self.status_at.elapsed().as_millis() > 250 { self.status = self.engine.status(); self.status_at = Instant::now(); }
        let clip = self.engine.take_clipped();
        if clip > 200 { self.toast("The signal is clipping. Turn on Prevent clipping or lower the gain.", true); }
        self.toasts.retain(|t| t.at.elapsed().as_secs_f32() < 4.5);
        if self.dirty.is_some_and(|t| t.elapsed().as_secs_f32() > 1.2) || (self.playing() && self.saved_pos.elapsed().as_secs() > 20) { self.saved_pos = Instant::now(); self.save(); }
        any
    }
    pub fn needs_wake(&self) -> bool { self.dirty.is_some() || !self.toasts.is_empty() || self.scanning.is_some() || self.more.busy() }
}

/// The track as a file on this computer: itself, or the downloaded copy of a server track.
fn here(t: Track) -> Option<Track> { if !t.remote() { return Some(t); } ao_net::download::local(&t.path).map(|path| Track { path, ..t }) }

/// Slider position to gain: roughly even loudness steps, exactly 1.0 at the top.
pub fn taper(v: f32) -> f32 { if v >= 0.999 { 1.0 } else if v <= 0.001 { 0.0 } else { v.powf(2.6) } }

fn cover(k: u64, size: u32, from: Option<PathBuf>) -> Option<RgbaImage> { art::load(k, size).or_else(|| { ao_library::scan::restore_art(&from?); art::load(k, size) }) }
fn run(j: Job, want: &AtomicU64) -> Done {
    match j {
        Job::Thumb(k, p) => Done::Thumb(k, cover(k, art::THUMB, p)),
        Job::Hero(k, p) => Done::Hero(k, cover(k, art::FULL, p).map(|i| { let p = art::palette(&i); (i, p) })),
        Job::Lyrics(t, false) => Done::Lyrics(t.id, false, Ok(lyrics::local(&t))),
        Job::Lyrics(t, true) => Done::Lyrics(t.id, true, lyrics::online(&t)),
        // Give up as soon as the listener has moved on.
        Job::Wave(t) => Done::Wave(t.id, analyze::analyze(&t.path, t.size, || want.load(Relaxed) == t.id)),
    }
}
