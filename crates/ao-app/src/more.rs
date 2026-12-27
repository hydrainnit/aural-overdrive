//! The rest of the app's state: profiles, listening history, sleep timer, test signals, artwork and
//! loudness jobs, and everything that reaches beyond this computer.
use crate::state::*;
use ao_engine::{Now, PlayState, TrackSpec};
use ao_library::{analyze, art, covers, history::{self, Play, Stats}, lists, norm, store, Library, Playlist, Track, TrackId};
use ao_net::{discord, download, remote, scrobble::{self, Accounts, Heard}, servers::{self, Server}, update::{self, Release}};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, AtomicUsize, Ordering::*}, Arc}, time::{Duration, Instant}};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Profile { pub id: u64, pub name: String, /** 0 initial, 1 preset drawing, 2 picture */ pub kind: u8, pub style: u8, pub hue: f32, /** artwork cache key */ pub image: u64 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles { pub list: Vec<Profile>, pub current: u64 }
impl Profiles {
    pub fn load() -> Self {
        store::set_profile(0);
        let mut p: Profiles = store::load("profiles.json");
        if p.list.is_empty() { p.list.push(Profile { hue: 0.58, ..Default::default() }); }
        if !p.list.iter().any(|x| x.id == p.current) { p.current = p.list[0].id; }
        store::set_profile(p.current);
        p
    }
    pub fn save(&self) { store::save_to(&store::root_dir().join("profiles.json"), self); }
    pub fn me(&self) -> &Profile { self.list.iter().find(|x| x.id == self.current).unwrap_or(&self.list[0]) }
    pub fn me_mut(&mut self) -> &mut Profile { let c = self.current; let i = self.list.iter().position(|x| x.id == c).unwrap_or(0); &mut self.list[i] }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sleep { At(Instant, u32), Track }
/// What a list of choices was opened for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick { Sort(usize), BandKind(usize), BandCh(usize), Country, Sleep, Export(u64), Server(usize) }
#[derive(Clone, Debug, Default)]
pub struct ChartRow { pub title: String, pub artist: String, pub art: u64, pub url: String, pub hit: Option<TrackId> }
pub struct Mix { pub name: String, pub why: String, pub ids: Vec<TrackId> }
#[derive(Default)]
pub struct Job2 { pub done: AtomicUsize, pub total: AtomicUsize, pub good: AtomicUsize, pub stop: AtomicBool }
pub struct Probe { pub back: Option<(TrackSpec, f64, bool)>, pub now: Now, pub what: i32 }

pub enum Net {
    Charts(Vec<ChartRow>), Cover { id: TrackId, art: u64, size: u64, mtime: u64, note: Option<String> }, CoversDone(usize, usize, Option<String>), Measured, Discord(String), Remote(remote::Cmd),
    Server(Result<Server, String>), Synced(String, Result<Vec<Track>, String>), Release(Result<Option<Release>, String>, bool), Got(Result<PathBuf, String>), Head(Result<PathBuf, String>), Sent(Vec<Heard>, Vec<Heard>, Option<String>),
    LastToken(Result<(String, String), String>), LastSession(Result<(String, String), String>), LbUser(Result<String, String>), Lists(Vec<(String, Result<Vec<lists::Entry>, String>)>), Restore(PathBuf), Backup(PathBuf), Avatar(u64), SaveList(u64, PathBuf), SaveEq(PathBuf), OpenUrl(String), Saved, Place(PathBuf),
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Waiting { last: Vec<Heard>, lb: Vec<Heard> }

pub struct More {
    pub profiles: Profiles, pub shots: bool, pub probe: Option<Probe>, pub sleep: Option<Sleep>, pub heard: f64, ticked: Instant, second: Instant, pub lyric_retry: Option<Instant>,
    pub hist: Vec<Play>, stats: Option<((usize, usize, u64), std::rc::Rc<Stats>)>, pub mixes: Option<(u64, std::rc::Rc<Vec<Mix>>)>, pub range: usize,
    pub charts: Vec<ChartRow>, pub charts_at: Option<Instant>, pub covers: Option<Arc<Job2>>, fresh: Vec<(TrackId, u64, u64, u64)>, fresh_at: Instant, pub measure: Option<Arc<Job2>>, album_gain: std::cell::RefCell<HashMap<u64, Option<f64>>>,
    pub accounts: Accounts, waiting: Waiting, sending: bool, pub last_token: Option<String>, pub note_scrobble: String, pub discord: Option<crossbeam_channel::Sender<discord::Msg>>, pub note_discord: String, told: (Option<TrackId>, bool, i64, String),
    pub servers: Vec<Server>, pub form: Server, pub pass: String, pub note_server: String, pub busy_server: bool, #[cfg(target_os = "macos")] pub haptics: Option<crate::haptics::Haptics>, pub down: download::Queue, /** the listener has not been told how the downloads went */ dl_open: bool, /** server tracks with a copy here */ pub here: HashSet<TrackId>,
    pub remote: Option<remote::Remote>, pub qr: Vec<Vec<bool>>, pub release: Option<Release>, pub note_update: String, pub update_at: Option<f32>, /** thousandths of the download that have arrived */ pub update_far: std::sync::Arc<std::sync::atomic::AtomicU32>, pub update_file: Option<PathBuf>, pub quit: bool,
    pub edit_home: bool, pub mini_at: crate::ui::Rect, pub who: bool, pub name: String, pub catch_key: Option<String>, pub set_tab: usize, pub sound_tab: usize, pub find: String, pub ab: Option<bool>, pub taps: Vec<f64>, pub round: bool, pub head_busy: Option<usize>, pub group_sort: usize, quiet_at: Option<Instant>, pub vol_at: f32, pub scale_drag: Option<f32>, pub vol_seen: f32, pub card: Option<(crate::ui::Rect, f32)>, raw_pal: Option<(u64, u8, art::Palette)>, pub maps: Vec<(u64, std::rc::Rc<crate::views::Map>)>, pub waves_at: usize, pub mini: bool, pub info: bool,
}
impl More {
    pub fn new(profiles: Profiles) -> Self {
        let name = profiles.me().name.clone();
        More { profiles, mini_at: Default::default(), shots: std::env::args().any(|a| a == "--shots"), probe: None, sleep: None, heard: 0.0, ticked: Instant::now(), second: Instant::now(), lyric_retry: None, hist: history::load(), stats: None, mixes: None, range: 0, charts: vec![], charts_at: None, covers: None, fresh: vec![], fresh_at: Instant::now(), measure: None, album_gain: Default::default(),
            accounts: store::load("accounts.json"), waiting: store::load("scrobbles.json"), sending: false, last_token: None, note_scrobble: String::new(), discord: None, note_discord: "Off".into(), told: (None, false, -1, String::new()),
            servers: vec![], form: Server::default(), pass: String::new(), note_server: String::new(), busy_server: false, #[cfg(target_os = "macos")] haptics: None, down: download::Queue::new(download::Rules { folder: store::music_dir(), limit: 0 }), dl_open: false, here: HashSet::new(), remote: None, qr: vec![], release: None, note_update: String::new(), update_at: None, update_far: Default::default(), update_file: None, quit: false,
            edit_home: false, who: false, name, catch_key: None, set_tab: 0, sound_tab: 0, find: String::new(), ab: None, taps: vec![], round: false, head_busy: None, group_sort: 0, quiet_at: None, vol_at: -9.0, scale_drag: None, vol_seen: -1.0, card: None, raw_pal: None, maps: vec![], waves_at: 0, mini: false, info: false }
    }
    pub fn busy(&self) -> bool { self.sleep.is_some() || self.covers.is_some() || self.measure.is_some() || self.busy_server || self.down.busy() || self.probe.is_some() || self.update_at.is_some() || !self.fresh.is_empty() }
}

/// Sections of the home page, in their first order.
pub const HOME: [(&str, &str); 9] = [("feature", "On the deck"), ("mixes", "Made for you"), ("week", "Your week"), ("recent", "Played lately"), ("graph", "Library portrait"), ("charts", "Charts"), ("hires", "Highest resolution"), ("new", "New arrivals"), ("loved", "Favourites")];
pub const COUNTRIES: [(&str, &str); 14] = [("us", "United States"), ("in", "India"), ("gb", "United Kingdom"), ("ca", "Canada"), ("au", "Australia"), ("de", "Germany"), ("fr", "France"), ("es", "Spain"), ("it", "Italy"), ("br", "Brazil"), ("mx", "Mexico"), ("jp", "Japan"), ("kr", "South Korea"), ("se", "Sweden")];
/// (action, label, default keys). "mod" is Command on a Mac and Ctrl elsewhere.
pub const ACTIONS: [(&str, &str, &str); 27] = [("play", "Play or pause", "space"), ("next", "Next track", "mod+right"), ("prev", "Previous track", "mod+left"), ("fwd", "Forward 5 seconds", "right"), ("back5", "Back 5 seconds", "left"), ("up", "Volume up", "up"), ("down", "Volume down", "down"), ("mute", "Mute", "m"), ("shuffle", "Shuffle", "s"), ("repeat", "Repeat", "r"), ("like", "Favourite", "h"), ("queue", "Up next", "q"),
    ("player", "Full player", "p"), ("lyrics", "Lyrics", "l"), ("scopes", "Scopes", "v"), ("info", "Audio info", "i"), ("full", "Full screen", "f"), ("mini", "Mini player", "mod+m"), ("home", "Go to Listen", "mod+1"), ("library", "Go to Library", "mod+2"), ("find", "Search", "mod+f"), ("scope", "Go to Scopes", "mod+4"), ("sound", "Go to Sound", "mod+5"), ("you", "Go to your listening", "mod+6"), ("settings", "Settings", "mod+,"), ("eq", "Equalizer on or off", "e"), ("scene", "Next background", "b")];

impl State {
    /// The listener's clock: a test signal does not disturb what the interface shows.
    pub fn clock(&self) -> Now { match &self.more.probe { Some(p) => p.now.clone(), None => self.engine.now() } }
    fn send(&self, n: impl FnOnce() -> Net + Send + 'static) { let (tx, w) = (self.done_tx.clone(), self.wake.clone()); std::thread::spawn(move || { let _ = tx.send(Done::Net(n())); w(); }); }

    // ---- profiles
    pub fn switch_profile(&mut self, id: u64) {
        if id == self.more.profiles.current { return; }
        self.leave();
        let mut p = self.more.profiles.clone(); p.current = id; p.save(); store::set_profile(id);
        self.set = store::load("settings.json"); self.user = store::load("user.json");
        self.lib = Arc::new(Library::build(store::load("library.json")));
        let shots = self.more.shots;
        self.more = More::new(p); self.more.shots = shots;
        self.queue = Default::default(); self.queue.shuffle = self.set.shuffle; self.queue.repeat = self.set.repeat;
        self.now = None; self.lyrics = None; self.open = false; self.panel = false; self.query.clear(); self.hits = Default::default(); self.hero_key = 0; self.pal = Default::default(); self.view = View::Listen; self.stack.clear(); self.view_n += 1; self.band = None;
        self.engine.set_volume(taper(self.set.volume)); self.engine.set_dsp(self.set.dsp()); self.engine.configure(self.set.engine());
        self.resume_session(); self.begin_links(); self.scan();
        let n = self.more.profiles.me().name.clone();
        self.toast(if n.is_empty() { "Welcome".into() } else { format!("Hello, {n}") }, false);
    }
    /// A new profile starts with the same music folders and its own everything else.
    pub fn add_profile(&mut self, name: &str) {
        let id = self.more.profiles.list.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let d = store::profile_dir(id);
        store::save_to(&d.join("settings.json"), &Settings { folders: self.set.folders.clone(), device: self.set.device.clone(), mode: self.set.mode, window: self.set.window, ..Default::default() });
        store::save_to(&d.join("library.json"), &self.lib.tracks.iter().filter(|t| !t.remote()).collect::<Vec<_>>());
        self.more.profiles.list.push(Profile { id, name: name.trim().into(), style: (id % 6) as u8, hue: (0.58 + id as f32 * 0.381).fract(), ..Default::default() });
        self.more.profiles.save();
        self.switch_profile(id);
    }
    /// Remove a profile and what it kept. Music files are never part of a profile.
    pub fn drop_profile(&mut self, id: u64) {
        if id == 0 || self.more.profiles.list.len() < 2 { return; }
        if id == self.more.profiles.current { let to = self.more.profiles.list.iter().find(|p| p.id != id).map(|p| p.id).unwrap_or(0); self.switch_profile(to); }
        self.more.profiles.list.retain(|p| p.id != id); self.more.profiles.save();
        let _ = std::fs::remove_dir_all(store::root_dir().join("profiles").join(id.to_string()));
    }
    /// Finish cleanly: the last play is counted, jobs stop, everything is on disk.
    pub fn leave(&mut self) {
        self.probe_end(false); self.heard_done(); self.engine.pause();
        for j in [&self.more.covers, &self.more.measure].into_iter().flatten() { j.stop.store(true, Relaxed); }
        if let Some(d) = &self.more.discord { let _ = d.send(discord::Msg::Set(Default::default(), None)); }
        #[cfg(target_os = "macos")]
        { self.more.haptics = None; }
        self.more.remote = None; self.more.down.stop();
        self.save();
    }

    // ---- history
    pub fn heard_done(&mut self) {
        let secs = std::mem::take(&mut self.more.heard);
        let Some(t) = self.now.and_then(|i| self.lib.get(i)).cloned() else { return };
        if secs < 10.0 || self.more.shots { return; }
        let at = history::now().saturating_sub(secs as u64);
        let p = Play { at, id: t.id, secs: secs as f32, title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), genre: t.genre.clone() };
        history::add(&p); self.more.hist.push(p);
        if secs >= 30.0 || secs >= t.secs * 0.5 { *self.user.plays.entry(t.id).or_default() += 1; }
        if scrobble::counts(t.secs, secs) {
            let h = heard(&t, at); let a = &self.more.accounts;
            if a.lastfm_on && !a.lastfm_session.is_empty() { self.more.waiting.last.push(h.clone()); }
            if a.lb_on && !a.lb_token.is_empty() { self.more.waiting.lb.push(h); }
            self.scrobble_send();
        }
    }
    pub fn stats(&mut self, range: usize) -> std::rc::Rc<Stats> {
        let now = history::now();
        let key = (range, self.more.hist.len(), now / 3600);
        if let Some((k, s)) = &self.more.stats { if *k == key { return s.clone(); } }
        let days = [7, 30, 365, 100_000][range.min(3)];
        let s = std::rc::Rc::new(history::stats(&self.more.hist, now.saturating_sub(days * 86400), now, history::zone(), [7, 30, 52 * 7, 52 * 7][range.min(3)]));
        self.more.stats = Some((key, s.clone()));
        s
    }

    // ---- recommendations, from this listener's own history and files alone
    pub fn mixes(&mut self) -> std::rc::Rc<Vec<Mix>> {
        let day = (history::now() as i64 + history::zone()) as u64 / 86400;
        let key = day << 24 ^ (self.lib.tracks.len() as u64) << 8 ^ (self.more.hist.len() / 12) as u64;
        if let Some((k, m)) = &self.more.mixes { if *k == key { return m.clone(); } }
        let now = history::now();
        let (mut love, mut last, mut taste): (HashMap<TrackId, f64>, HashMap<TrackId, u64>, HashMap<String, f64>) = Default::default();
        for p in &self.more.hist { let age = now.saturating_sub(p.at) as f64 / 86400.0; let w = p.secs as f64 / 200.0 * 0.5f64.powf(age / 21.0); *love.entry(p.id).or_default() += w; last.entry(p.id).and_modify(|x| *x = (*x).max(p.at)).or_insert(p.at); for a in ao_library::split_artists(&p.artist) { *taste.entry(norm(&a)).or_default() += w; } }
        for i in &self.user.favourites { *love.entry(*i).or_default() += 2.0; }
        for (i, r) in &self.user.ratings { *love.entry(*i).or_default() += (*r as f64 - 5.0) * 0.4; }
        // The same day always deals the same hand.
        let luck = |i: TrackId, s: u64| ((i ^ day.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ s).wrapping_mul(0xD6E8_FEB8_6659_FD93).rotate_left(31).wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 40) as f64 / 16_777_216.0;
        let lib = self.lib.clone();
        let deal = |salt: u64, n: usize, f: &dyn Fn(&Track) -> Option<f64>| -> Vec<TrackId> {
            let mut v: Vec<(f64, &Track)> = lib.tracks.iter().filter_map(|t| f(t).map(|w| (w + luck(t.id, salt), t))).collect();
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            // No artist more than three times, so a mix stays a mix.
            let mut c: HashMap<u64, u32> = HashMap::new();
            v.into_iter().filter(|(_, t)| { let k = c.entry(lib.lead.get(&t.id).copied().unwrap_or(0)).or_default(); *k += 1; *k <= 3 }).take(n).map(|x| x.1.id).collect()
        };
        let mut out = vec![];
        let fit = |t: &Track| ao_library::split_artists(&t.artist).iter().map(|a| taste.get(&norm(a)).copied().unwrap_or(0.0)).fold(0.0, f64::max);
        if love.values().filter(|w| **w > 0.0).count() >= 5 { out.push(Mix { name: "Daily mix".into(), why: "What you keep coming back to, reshuffled each day".into(), ids: deal(1, 30, &|t| Some(love.get(&t.id).copied().unwrap_or(0.0).min(3.0) * 0.5 + fit(t).min(6.0) * 0.12)) }); }
        if !last.is_empty() { out.push(Mix { name: "Never played".into(), why: "In your library, waiting for a first listen".into(), ids: deal(2, 30, &|t| (!last.contains_key(&t.id)).then(|| fit(t).min(6.0) * 0.1)) }); }
        out.push(Mix { name: "Rediscover".into(), why: "Favourites you have not heard for a while".into(), ids: deal(3, 30, &|t| { let l = *last.get(&t.id)?; (now.saturating_sub(l) > 21 * 86400).then(|| love.get(&t.id).copied().unwrap_or(0.0).min(2.0)) }) });
        if let Some(g) = lib.genres.iter().filter(|g| g.tracks.len() >= 8).max_by(|a, b| luck(a.key, 4).total_cmp(&luck(b.key, 4))) { let s: HashSet<TrackId> = g.tracks.iter().copied().collect(); out.push(Mix { name: format!("{} today", g.name), why: "One corner of your library, a new pick each day".into(), ids: deal(5, 30, &|t| s.contains(&t.id).then_some(0.0)) }); }
        out.push(Mix { name: "Late hours".into(), why: "The quieter, slower side, picked from the sound itself".into(), ids: { let v: Vec<TrackId> = lib.tracks.iter().filter(|t| !t.remote()).filter_map(|t| analyze::cached(&t.path, t.size).and_then(|a| a.lufs).map(|l| (l, t.id))).filter(|x| x.0 < -13.5).map(|x| x.1).collect(); let s: HashSet<TrackId> = v.into_iter().collect(); deal(6, 24, &|t| s.contains(&t.id).then_some(0.0)) } });
        out.push(Mix { name: "Reference disc".into(), why: "The best recordings here, for listening closely".into(), ids: deal(7, 24, &|t| t.hires().then(|| (t.rate as f64 / 96000.0).min(2.0) * 0.25)) });
        out.retain(|m| m.ids.len() >= 5);
        let out = std::rc::Rc::new(out);
        self.more.mixes = Some((key, out.clone()));
        out
    }
    pub fn play_mix(&mut self, ids: &[TrackId]) { self.queue.shuffle = false; self.play(ids, 0); }

    /// A greeting that knows the hour, the day and what has been going on.
    pub fn greeting(&mut self) -> (String, String) {
        let t = history::now() as i64 + history::zone();
        let (h, day) = (t.rem_euclid(86400) / 3600, t.div_euclid(86400));
        let pick = |v: &[&str]| v[((day * 7 + h / 3).unsigned_abs() as usize) % v.len()].to_string();
        let hi = match h { 5..=11 => pick(&["Good morning", "Morning", "Rise and listen"]), 12..=16 => pick(&["Good afternoon", "Hello again", "Afternoon"]), 17..=21 => pick(&["Good evening", "Evening", "Welcome back"]), _ => pick(&["Still up", "Late one", "Good night music"]) };
        let name = self.more.profiles.me().name.clone();
        let s = self.stats(0);
        let wd = (day + 3).rem_euclid(7);
        let mut sub = vec![];
        if s.streak >= 3 { sub.push(format!("{} days of listening in a row.", s.streak)); }
        if let Some((a, secs)) = s.artists.first().filter(|x| x.1 > 1200.0) { sub.push(format!("{a} has had {} of your week.", crate::views::span(*secs))); }
        if s.first_heard >= 5 { sub.push(format!("{} tracks heard for the first time this week.", s.first_heard)); }
        if wd >= 5 { sub.push("A good day for a whole album.".into()); }
        if h >= 22 || h < 5 { sub.push("Headphones on. Late hours is ready below.".into()); }
        if sub.is_empty() { sub.push(match self.lib.tracks.len() { 0 => "Let’s bring your music in.".into(), n => format!("{n} tracks, all yours.") }); }
        let sub = sub[((day * 5 + h / 2).unsigned_abs() as usize) % sub.len()].clone();
        (if name.is_empty() { hi } else { format!("{hi}, {name}") }, sub)
    }

    // ---- test signals
    pub fn probe(&mut self, path: &str, what: i32) {
        let playing = self.playing();
        let (back, now) = match self.more.probe.take() { Some(p) => (p.back, p.now), None => { let mut n = self.engine.now(); let b = self.queue.current().and_then(|e| self.spec(e, self.pass + 1)).map(|s| (s, n.secs, playing)); n.state = if n.state == PlayState::Playing { PlayState::Paused } else { n.state }; (b, n) } };
        self.engine.set_next(None);
        self.engine.play(TrackSpec { token: u64::MAX >> 1, path: path.into(), gain: Default::default() }, 0.0);
        self.more.probe = Some(Probe { back, now, what });
    }
    pub fn probe_end(&mut self, resume: bool) {
        let Some(p) = self.more.probe.take() else { return };
        match p.back { Some((s, at, was)) => { self.pass += 1; if was || resume { self.engine.play(s, at); } else { self.engine.cue(s, at); } } None => self.engine.stop() }
        self.send_next();
    }

    /// How the cover's colours are read: as they are, mostly its main colour, or turned up.
    pub fn now_pal(&mut self) {
        let m = self.set.cover_mode;
        if let Some((k, x, raw)) = self.more.raw_pal { if k == self.hero_key && x == m { return; } if k == self.hero_key { self.pal = raw; } }
        let raw = self.pal;
        self.more.raw_pal = Some((self.hero_key, m, raw));
        if raw.grey { return; }
        let h = |c: [f32; 3]| art::hsl(c);
        self.pal.c = match m {
            1 => { let (a, s, l) = h(raw.c[0]); [(0.0, 1.0), (0.03, 0.72), (-0.03, 0.85), (0.06, 0.5)].map(|(d, k)| art::from_hsl(a + d, s, (l * k).clamp(0.05, 0.8))) }
            2 => raw.c.map(|c| { let (a, s, l) = h(c); art::from_hsl(a, (s * 1.7 + 0.15).min(1.0), l.clamp(0.42, 0.62)) }),
            _ => raw.c,
        };
    }

    // ---- once per frame
    pub fn tick(&mut self) -> bool {
        let dt = self.more.ticked.elapsed().as_secs_f64(); self.more.ticked = Instant::now();
        if self.more.probe.is_none() && self.playing() { self.more.heard += dt.min(1.0); }
        self.listen.focus = self.set.focus; self.listen.sens = self.set.sens;
        if let Some(Sleep::At(t, _)) = self.more.sleep {
            let left = t.saturating_duration_since(Instant::now()).as_secs_f32();
            if left <= 0.0 { self.more.sleep = None; self.engine.pause(); self.more.quiet_at = Some(Instant::now()); self.toast("Good night", false); self.save_soon(); }
            else if left < 12.0 && self.playing() { self.engine.set_volume(taper(self.set.volume) * (left / 12.0).powi(2)); }
        }
        // The level comes back only after the last sound has gone.
        if self.more.quiet_at.is_some_and(|t| t.elapsed().as_millis() > 1500 + self.set.fade_ms as u128 || self.playing()) { self.more.quiet_at = None; self.engine.set_volume(taper(self.set.volume)); }
        if self.more.lyric_retry.is_some_and(|t| t.elapsed().as_secs() > 40) && self.set.auto_lyrics { self.more.lyric_retry = None; self.find_lyrics(); }
        if !self.more.fresh.is_empty() && self.more.fresh_at.elapsed().as_secs() >= 3 { self.covers_in(); }
        if self.more.second.elapsed().as_millis() < 500 { return false; }
        self.more.second = Instant::now();
        self.tell_discord(); self.tell_remote();
        false
    }

    // ---- artwork
    pub fn after_scan(&mut self) { self.more.album_gain.borrow_mut().clear(); if self.set.auto_art && !self.more.shots { self.fetch_covers(); } if let Some(r) = &self.more.remote { *r.sh.lib.lock() = self.lib.clone(); } }
    pub fn no_cover(&self) -> usize { self.lib.tracks.iter().filter(|t| t.art == 0 && !t.remote()).count() }
    pub fn fetch_covers(&mut self) { if std::env::var_os("AO_FUZZ").is_some() { return; }
        if self.more.covers.is_some() { return; }
        // A miss is remembered for a month.
        let mut miss: HashMap<TrackId, u64> = store::load("art-misses.json");
        let now = history::now(); miss.retain(|_, t| now.saturating_sub(*t) < 30 * 86400);
        let todo: Vec<Track> = self.lib.tracks.iter().filter(|t| t.art == 0 && !t.remote() && !miss.contains_key(&t.id)).cloned().collect();
        if todo.is_empty() { return; }
        let j = Arc::new(Job2::default()); j.total.store(todo.len(), Relaxed); self.more.covers = Some(j.clone());
        let (tx, wake, dir) = (self.done_tx.clone(), self.wake.clone(), store::data_dir());
        std::thread::spawn(move || {
            let mut had: HashMap<(String, String), Option<Vec<u8>>> = HashMap::new();
            let (mut good, mut bad, mut why) = (0, 0, None);
            for t in todo {
                if j.stop.load(Relaxed) { return; }
                let k = (norm(&t.artist), norm(&t.album));
                let found = match had.get(&k) { Some(f) => f.clone(), None => match covers::find(&t) {
                    Ok(f) => { had.insert(k, f.clone()); std::thread::sleep(Duration::from_millis(3200)); f }
                    // Offline or refused: stop quietly and try again another time.
                    Err(e) => { why = Some(e); break; }
                } };
                match found {
                    None => { miss.insert(t.id, now); store::save_to(&dir.join("art-misses.json"), &miss); bad += 1; }
                    Some(b) => {
                        let note = covers::embed(&t.path, &b).err();
                        let a = art::store(&b);
                        let m = std::fs::metadata(&t.path).ok();
                        let (size, mtime) = (m.as_ref().map(|m| m.len()).unwrap_or(t.size), m.and_then(|m| m.modified().ok()).and_then(|x| x.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(t.mtime));
                        if a != 0 { good += 1; if size != t.size { analyze::carry(&t.path, t.size, size); } let _ = tx.send(Done::Net(Net::Cover { id: t.id, art: a, size, mtime, note })); }
                    }
                }
                j.done.fetch_add(1, Relaxed); j.good.store(good, Relaxed); wake();
            }
            let _ = tx.send(Done::Net(Net::CoversDone(good, bad, why))); wake();
        });
    }
    fn covers_in(&mut self) {
        let f: HashMap<TrackId, (u64, u64, u64)> = std::mem::take(&mut self.more.fresh).into_iter().map(|(i, a, s, m)| (i, (a, s, m))).collect();
        let mut t = self.lib.tracks.clone();
        for t in &mut t { if let Some((a, s, m)) = f.get(&t.id) { t.art = *a; t.size = *s; t.mtime = *m; } }
        store::save("library.json", &t);
        self.lib = Arc::new(Library::build(t)); self.shown.0.0 = 99;
        if let Some(n) = self.now.filter(|n| f.contains_key(n)) { if let Some(t) = self.lib.get(n) { self.hero(art_key(t)); } }
    }

    // ---- loudness
    /// Album gain worked out from AO's own measurements when the files carry none.
    pub fn album_gain(&self, id: TrackId) -> Option<f64> {
        if self.set.normalization != 2 { return None; }
        let al = &self.lib.albums[*self.lib.album_of.get(&id)?];
        *self.more.album_gain.borrow_mut().entry(al.key).or_insert_with(|| {
            let (mut e, mut s) = (0.0, 0.0);
            for t in al.tracks.iter().filter_map(|i| self.lib.get(*i)) { let l = analyze::cached(&t.path, t.size)?.lufs?; e += 10f64.powf(l / 10.0) * t.secs; s += t.secs; }
            (s > 0.0).then(|| -18.0 - 10.0 * (e / s).log10())
        })
    }
    pub fn measure_all(&mut self) {
        if let Some(j) = self.more.measure.take() { j.stop.store(true, Relaxed); return; }
        let v: Vec<Track> = self.lib.tracks.iter().filter(|t| !t.remote()).cloned().collect();
        let j = Arc::new(Job2::default()); j.total.store(v.len(), Relaxed); self.more.measure = Some(j.clone());
        let (tx, wake) = (self.done_tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let next = AtomicUsize::new(0);
            let n = std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(2).clamp(1, 4);
            std::thread::scope(|s| for _ in 0..n { s.spawn(|| while let Some(t) = v.get(next.fetch_add(1, Relaxed)) { if j.stop.load(Relaxed) { break; } if analyze::analyze(&t.path, t.size, || !j.stop.load(Relaxed)).is_some() { j.good.fetch_add(1, Relaxed); } if j.done.fetch_add(1, Relaxed) % 8 == 0 { wake(); } }); });
            if !j.stop.load(Relaxed) { let _ = tx.send(Done::Net(Net::Measured)); wake(); }
        });
    }

    // ---- links
    pub fn begin_links(&mut self) {
        self.engine.set_lag(self.lag());
        if self.more.shots { return; }
        self.more.servers = servers::load();
        self.dl_rules(); self.dl_mark();
        let d = self.dl_dir(); std::thread::spawn(move || download::sweep(&d));
        self.link_discord(); self.link_remote(); self.scrobble_send();
        #[cfg(target_os = "macos")]
        self.link_haptics();
        if self.set.charts { self.load_charts(); }
        std::thread::spawn(|| update::tidy(&store::cache_dir().join("update")));
        if self.set.check_updates { self.check_update(false); }
    }
    /// Start, stop or adjust the trackpad taps to match the settings.
    #[cfg(target_os = "macos")]
    pub fn link_haptics(&mut self) {
        let f = self.set.haptics;
        if !f.on || self.more.shots { self.more.haptics = None; return; }
        match &self.more.haptics { Some(h) => h.set(f), None => self.more.haptics = Some(crate::haptics::Haptics::start(self.engine.feed(), f)) }
    }
    pub fn link_discord(&mut self) { if std::env::var_os("AO_FUZZ").is_some() { return; }
        if self.set.presence.on && self.more.discord.is_none() { let (tx, w) = (self.done_tx.clone(), self.wake.clone()); self.more.discord = Some(discord::start(move |s| { let _ = tx.send(Done::Net(Net::Discord(s))); w(); })); }
        self.more.told.2 = -1; self.more.told.0 = None; self.more.told.3 = "\0".into();
    }
    pub fn playing_now(&self) -> Option<discord::Playing> {
        let t = self.lib.get(self.now?)?; let n = self.clock();
        let p = self.status.path.as_ref();
        let lyric = self.lyrics.as_ref().and_then(|l| l.at(n.secs).map(|i| l.lines[i].text.clone())).unwrap_or_default();
        Some(discord::Playing { title: t.title.clone(), artist: ao_library::show_artists(&t.artist), album: t.album.clone(), year: t.year, genre: t.genre.clone(), format: t.format(), path: p.map(|p| match p.verdict { ao_engine::Verdict::BitPerfect => "Bit-perfect", ao_engine::Verdict::Untouched => "Untouched", _ => "Processed" }).unwrap_or("").into(), output: p.map(|p| p.output.device.clone()).unwrap_or_default(), lyric, preset: if self.set.eq_on { self.set.eq_name.clone() } else { String::new() }, secs: n.secs, dur: n.duration, playing: n.state == PlayState::Playing })
    }
    fn tell_discord(&mut self) {
        let Some(d) = &self.more.discord else { return };
        let p = self.playing_now();
        let (secs, on) = p.as_ref().map(|p| (p.secs, p.playing)).unwrap_or((0.0, false));
        // Positions extrapolate, so only a jump counts as news.
        let base = history::now() as i64 - secs as i64;
        let words = p.as_ref().map(|p| { let c = &self.set.presence; format!("{}|{}|{}", discord::fill(&c.line1, p), discord::fill(&c.line2, p), discord::fill(&c.hover, p)) }).unwrap_or_default();
        let new = (self.now, on, if on { base } else { 0 }, words);
        if new.0 == self.more.told.0 && new.1 == on && new.1 == self.more.told.1 && (new.2 - self.more.told.2).abs() <= 2 && new.3 == self.more.told.3 { return; }
        self.more.told = new;
        let _ = d.send(discord::Msg::Set(self.set.presence.clone(), p));
    }
    pub fn link_remote(&mut self) { if std::env::var_os("AO_FUZZ").is_some() { return; }
        if !self.set.remote { self.more.remote = None; self.more.qr.clear(); return; }
        if self.more.remote.is_some() { return; }
        let (tx, w) = (self.done_tx.clone(), self.wake.clone());
        match remote::Remote::start(self.lib.clone(), move |c| { let _ = tx.send(Done::Net(Net::Remote(c))); w(); }) { Ok(r) => { self.more.qr = ao_net::qr(&r.url()); self.more.remote = Some(r); } Err(e) => { self.set.remote = false; self.toast(e, true); } }
    }
    fn tell_remote(&mut self) {
        let Some(r) = &self.more.remote else { return };
        let n = self.clock(); let t = self.now.and_then(|i| self.lib.get(i));
        let next: Vec<_> = self.queue.items.iter().enumerate().skip(self.queue.at + 1).take(20).filter_map(|(i, e)| self.lib.get(e.id).map(|t| { let mut v = ao_net::browse::song(t); v["i"] = i.into(); v })).collect();
        let rgb = |c: [f32; 3]| c.map(|x| format!("{:.0}", x * 255.0)).join(",");
        {
            let mut l = r.sh.lists.lock();
            if l.loved != self.user.favourites { l.loved = self.user.favourites.clone(); }
            if l.recent != self.user.recent { l.recent = self.user.recent.clone(); }
            if l.lists.len() != self.user.playlists.len() || l.lists.iter().zip(&self.user.playlists).any(|(a, b)| a.0 != b.id || a.1 != b.name || a.2 != b.tracks) { l.lists = self.user.playlists.iter().map(|p| (p.id, p.name.clone(), p.tracks.clone())).collect(); }
        }
        *r.sh.state.lock() = serde_json::json!({ "id": t.map(|t| t.id.to_string()).unwrap_or_default(), "title": t.map(|t| t.title.as_str()).unwrap_or(""), "artist": t.map(|t| ao_library::show_artists(&t.artist)).unwrap_or_default(), "album": t.map(|t| t.album.as_str()).unwrap_or(""), "art": t.map(|t| format!("{:x}", art_key(t))).unwrap_or_default(), "c": [rgb(self.pal.c[0]), rgb(self.pal.c[1])], "playing": n.state == PlayState::Playing, "secs": n.secs, "dur": n.duration, "volume": self.set.volume, "liked": self.now.is_some_and(|i| self.liked(i)), "shuffle": self.queue.shuffle, "repeat": match self.queue.repeat { crate::player::Repeat::Off => 0, crate::player::Repeat::All => 1, crate::player::Repeat::One => 2 }, "next": next });
    }
    pub fn scrobble_now(&mut self) {
        let a = self.more.accounts.clone();
        if self.more.shots || !(a.lastfm_on || a.lb_on) { return; }
        if let Some(t) = self.now.and_then(|i| self.lib.get(i)) { let h = heard(t, history::now()); std::thread::spawn(move || scrobble::now_playing(&a, &h)); }
    }
    fn scrobble_send(&mut self) {
        if self.more.shots { return; }
        store::save("scrobbles.json", &self.more.waiting);
        if self.more.sending || (self.more.waiting.last.is_empty() && self.more.waiting.lb.is_empty()) { return; }
        self.more.sending = true;
        let (a, mut w) = (self.more.accounts.clone(), std::mem::take(&mut self.more.waiting));
        self.send(move || { let e = scrobble::send(&a, &mut w.last, &mut w.lb).err(); Net::Sent(w.last, w.lb, e) });
    }
    pub fn save_accounts(&mut self) {
        if self.more.shots { return; }
        store::save("accounts.json", &self.more.accounts);
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(store::data_dir().join("accounts.json"), std::fs::Permissions::from_mode(0o600)); }
    }
    pub fn lastfm_begin(&mut self) { if std::env::var_os("AO_FUZZ").is_some() { return; } let a = self.more.accounts.clone(); self.more.note_scrobble = "Asking Last.fm…".into(); self.send(move || Net::LastToken(scrobble::lastfm_begin(&a))); }
    pub fn lastfm_finish(&mut self) { if let Some(t) = self.more.last_token.clone() { let a = self.more.accounts.clone(); self.send(move || Net::LastSession(scrobble::lastfm_finish(&a, &t))); } }
    pub fn lb_check(&mut self) { if std::env::var_os("AO_FUZZ").is_some() { return; } let t = self.more.accounts.lb_token.clone(); self.send(move || Net::LbUser(scrobble::lb_check(&t))); }
    pub fn server_connect(&mut self) { if std::env::var_os("AO_FUZZ").is_some() { return; } let (f, p) = (self.more.form.clone(), std::mem::take(&mut self.more.pass)); self.more.busy_server = true; self.more.note_server = "Connecting…".into(); self.send(move || Net::Server(Server::connect(f.kind, &f.url, &f.user, &p))); }
    pub fn server_sync(&mut self, s: Server) { self.more.busy_server = true; self.more.note_server = format!("Reading {}…", s.name); self.send(move || { let r = s.sync(&|_| {}); Net::Synced(s.id.clone(), r) }); }
    pub fn server_drop(&mut self, i: usize) { let s = self.more.servers.remove(i); servers::save(&self.more.servers); let pre = format!("ao:net/{}/", s.id); let t: Vec<Track> = self.lib.tracks.iter().filter(|t| !t.path.to_string_lossy().starts_with(&pre)).cloned().collect(); self.more.note_server = format!("Disconnected from {}", s.name); self.set_tracks(t); self.keep_copies(); }
    /// Copies whose server is gone stay in the library as ordinary files.
    fn keep_copies(&mut self) { if download::orphans(&self.lib.tracks) { let d = self.dl_dir(); if self.set.folders.iter().any(|f| d.starts_with(f)) { self.scan(); } else { self.add_folder(d); } } }
    fn set_tracks(&mut self, t: Vec<Track>) { let t = download::once(t); store::save("library.json", &t); self.lib = Arc::new(Library::build(t)); self.view_n += 1; self.dl_mark(); self.after_scan(); if !self.query.is_empty() { self.search(); } }
    pub fn dl_dir(&self) -> PathBuf { self.set.dl_dir.clone().unwrap_or_else(store::music_dir) }
    pub fn dl_rules(&self) { self.more.down.rules(download::Rules { folder: self.dl_dir(), limit: self.set.dl_max as u64 * 1_000_000 }); }
    fn dl_mark(&mut self) { let all = download::all(); self.more.here = self.lib.tracks.iter().filter(|t| t.remote() && t.path.to_str().is_some_and(|p| all.contains(p))).map(|t| t.id).collect(); }
    /// Which of these are on a server and not here yet.
    pub fn dl_missing(&self, ids: &[TrackId]) -> Vec<TrackId> { ids.iter().copied().filter(|i| !self.more.here.contains(i) && self.lib.get(*i).is_some_and(|t| t.path.starts_with("ao:net"))).collect() }
    pub fn download(&mut self, ids: &[TrackId]) {
        if std::env::var_os("AO_FUZZ").is_some() { return; }
        self.dl_rules();
        let v: Vec<Track> = ids.iter().filter_map(|i| self.lib.get(*i)).cloned().collect();
        let (tx, w) = (self.done_tx.clone(), self.wake.clone());
        if !self.more.dl_open { self.more.down.clear(); }
        let n = self.more.down.add(v, move |_, _| { let _ = tx.send(Done::Net(Net::Saved)); w(); });
        if n > 0 { self.more.dl_open = true; self.toast(if n == 1 { "Downloading 1 track".to_string() } else { format!("Downloading {n} tracks") }, false); }
    }
    pub fn dl_remove(&mut self, id: TrackId) {
        let Some(p) = self.lib.get(id).map(|t| t.path.clone()) else { return };
        match download::remove(&p) { Ok(()) => { self.toast("Removed from this computer. It still streams from your server.", false); } Err(e) => self.toast(e, true) }
        self.dl_mark();
    }
    pub fn load_charts(&mut self) {
        if (self.more.shots && std::env::var_os("AO_CHARTS").is_none()) || self.more.charts_at.is_some_and(|t| t.elapsed().as_secs() < if self.more.charts.is_empty() { 60 } else { 600 }) { return; }
        self.more.charts_at = Some(Instant::now());
        let c = self.set.country.clone();
        self.send(move || Net::Charts(ao_net::charts(&c).unwrap_or_default().into_iter().map(|x| ChartRow { title: x.title, artist: x.artist, art: x.art, url: x.url, hit: None }).collect()));
    }
    fn match_charts(&mut self) { let lib = self.lib.clone(); for c in &mut self.more.charts { c.hit = lists::resolve(&lib, &[lists::Entry { title: c.title.clone(), artist: c.artist.clone(), ..Default::default() }]).0.first().copied(); } }
    pub fn check_update(&mut self, asked: bool) { if std::env::var_os("AO_FUZZ").is_some() { return; } if asked { self.more.note_update = "Checking…".into(); } self.send(move || Net::Release(update::latest(&update::base(), REPO), asked)); }
    pub fn get_update(&mut self) {
        let Some(a) = self.more.release.as_ref().and_then(|r| r.file.clone()) else { return };
        if self.more.update_at.is_some() { return; }
        self.more.update_at = Some(0.0); self.more.note_update = "Downloading…".into();
        let d = store::cache_dir().join("update"); let _ = std::fs::create_dir_all(&d);
        let far = self.more.update_far.clone(); far.store(0, std::sync::atomic::Ordering::Relaxed);
        self.send(move || Net::Got(update::download(&a, &d, |x| far.store((x * 1000.0) as u32, std::sync::atomic::Ordering::Relaxed))));
    }
    pub fn get_head(&mut self, i: usize) { if std::env::var_os("AO_FUZZ").is_some() { return; }
        self.more.head_busy = Some(i);
        let (_, u, _) = crate::views::HEADS[i];
        self.send(move || Net::Head((|| {
            let d = store::root_dir().join("heads"); std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            let p = d.join(u.rsplit('/').next().unwrap_or("head.sofa"));
            if !p.exists() { let t = p.with_extension("part"); let r = ao_net::agent(60).get(&format!("https://sofacoustics.org/data/database/{u}")).call().map_err(ao_net::plain)?; std::io::copy(&mut std::io::Read::take(r.into_reader(), 80 << 20), &mut std::fs::File::create(&t).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?; ao_engine::room::check_sofa(&t)?; std::fs::rename(&t, &p).map_err(|e| e.to_string())?; }
            Ok(p)
        })()));
    }
    pub fn use_head(&mut self, p: PathBuf) { match ao_engine::room::check_sofa(&p) { Ok(()) => { self.set.sofa = Some(p); self.set.head = 3; self.output_changed(); } Err(e) => self.toast(format!("That head file cannot be used: {e}"), true) } }

    // ---- timing
    /// Milliseconds the pictures wait for the sound beyond what the device reports.
    pub fn lag(&self) -> i32 { if !self.set.lag_auto { return self.set.lag; } let k = self.status.devices.iter().find(|d| self.set.device.as_ref().map_or(d.is_default, |x| *x == d.id)).map(|d| d.kind.to_lowercase()).unwrap_or_default(); self.set.lag + if k.contains("bluetooth") { 180 } else if k.contains("airplay") { 2000 } else { 0 } }

    // ---- lists, backup
    pub fn import_lists(&mut self, v: Vec<PathBuf>) { self.send(move || Net::Lists(v.into_iter().map(|p| (p.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default(), lists::read(&p))).collect())); }
    fn backup(&self) -> serde_json::Value {
        // Paths travel with ids so another computer can find the same tracks by name.
        let e = |v: &[TrackId]| v.iter().filter_map(|i| self.lib.get(*i)).map(|t| serde_json::json!({ "path": t.path, "title": t.title, "artist": t.artist, "album": t.album, "secs": t.secs })).collect::<Vec<_>>();
        serde_json::json!({ "app": "Aural Overdrive", "version": 1, "settings": self.set, "favourites": e(&self.user.favourites), "playlists": self.user.playlists.iter().map(|p| serde_json::json!({ "name": p.name, "tracks": e(&p.tracks) })).collect::<Vec<_>>(), "ratings": self.user.ratings.iter().filter_map(|(i, r)| self.lib.get(*i).map(|t| serde_json::json!({ "path": t.path, "title": t.title, "artist": t.artist, "album": t.album, "secs": t.secs, "stars": *r }))).collect::<Vec<_>>() })
    }
    fn restore(&mut self, p: &Path) -> Result<(), String> {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(p).map_err(|e| e.to_string())?).map_err(|_| "That is not an AO backup")?;
        if v["app"] != "Aural Overdrive" { return Err("That is not an AO backup".into()); }
        let mut s: Settings = serde_json::from_value(v["settings"].clone()).map_err(|_| "The settings in that file are damaged")?;
        // Folders, devices and window places belong to this computer.
        s.folders = self.set.folders.clone(); s.dl_dir = self.set.dl_dir.clone(); s.device = self.set.device.clone(); s.window = self.set.window; s.mini_at = None; s.remote = self.set.remote; if s.sofa.as_ref().is_some_and(|p| !p.exists()) { s.sofa = None; s.head = 1; }
        let one = |x: &serde_json::Value| lists::Entry { path: x["path"].as_str().map(PathBuf::from), title: x["title"].as_str().unwrap_or("").into(), artist: x["artist"].as_str().unwrap_or("").into(), album: x["album"].as_str().unwrap_or("").into(), secs: x["secs"].as_f64().unwrap_or(0.0) };
        let all = |x: &serde_json::Value| x.as_array().into_iter().flatten().map(one).collect::<Vec<_>>();
        for i in lists::resolve(&self.lib, &all(&v["favourites"])).0 { if !self.user.favourites.contains(&i) { self.user.favourites.push(i); } }
        for l in v["playlists"].as_array().into_iter().flatten() { let (t, m) = lists::resolve(&self.lib, &all(&l["tracks"])); let n = l["name"].as_str().unwrap_or("Playlist").to_string(); if !self.user.playlists.iter().any(|p| p.name == n && p.tracks == t) { self.add_list(n, t, m); } }
        for r in v["ratings"].as_array().into_iter().flatten() { if let Some(i) = lists::resolve(&self.lib, &[one(r)]).0.first() { self.user.ratings.insert(*i, r["stars"].as_u64().unwrap_or(0).min(10) as u8); } }
        self.set = s; self.engine.set_volume(taper(self.set.volume)); self.dsp_changed(); self.output_changed(); self.begin_links(); self.save();
        Ok(())
    }
    pub fn add_list(&mut self, name: String, tracks: Vec<TrackId>, missing: Vec<String>) -> u64 { let id = self.user.playlists.iter().map(|p| p.id).max().unwrap_or(0) + 1; self.user.playlists.push(Playlist { id, name, tracks, missing }); self.save_soon(); id }

    pub fn net(&mut self, n: Net) {
        match n {
            Net::Charts(c) => if !c.is_empty() { self.more.charts = c; self.match_charts(); },
            Net::Cover { id, art, size, mtime, note } => { if self.more.fresh.is_empty() { self.more.fresh_at = Instant::now(); } self.more.fresh.push((id, art, size, mtime)); if let Some(e) = note { let t = self.lib.get(id).map(|t| t.title.clone()).unwrap_or_default(); self.toast(format!("Showing a cover for {t}, but not saved in the file. {e}."), true); } }
            Net::CoversDone(good, _, why) => { self.more.covers = None; if good > 0 { self.toast(format!("Added artwork to {good} {}", if good == 1 { "track" } else { "tracks" }), false); } else if let Some(e) = why { let _ = e; } }
            Net::Measured => { self.more.measure = None; self.more.album_gain.borrow_mut().clear(); self.more.mixes = None; self.send_next(); self.toast("Loudness measured for the whole library", false); }
            Net::Discord(s) => self.more.note_discord = s,
            Net::Remote(c) => { use remote::Cmd::*; match c { Toggle => self.toggle(), Next => self.next(), Prev => self.prev(), Seek(s) => self.engine.seek(s), Volume(v) => self.volume(v), Shuffle => self.set_shuffle(), Repeat => self.cycle_repeat(), Jump(i) => self.jump(i), Open(t, at, mix) => if mix { self.shuffle_all(&t); } else { self.play(&t, at); }, Like => if let Some(i) = self.now { self.like(i); }, Play(i) => if self.lib.get(i).is_some() { self.play(&[i], 0); }, PlayNext(i) => if self.lib.get(i).is_some() { self.queue.play_next(i); self.send_next(); } } self.tell_remote(); }
            Net::Server(r) => match r { Ok(s) => { self.more.servers.push(s.clone()); servers::save(&self.more.servers); self.more.form = Server { kind: s.kind, ..Default::default() }; self.server_sync(s); } Err(e) => { self.more.busy_server = false; self.more.note_server = e; } },
            Net::Synced(id, r) => { self.more.busy_server = false; match r { Ok(v) => { let pre = format!("ao:net/{id}/"); let n = v.len(); let mut t: Vec<Track> = self.lib.tracks.iter().filter(|t| !t.path.to_string_lossy().starts_with(&pre)).cloned().collect(); t.extend(v); self.set_tracks(t); self.keep_copies(); self.more.note_server = format!("{n} tracks ready to stream"); } Err(e) => self.more.note_server = e } }
            Net::Release(r, asked) => match r { Ok(Some(r)) => { let new = update::newer(&r.version, env!("CARGO_PKG_VERSION")); self.more.note_update = if new { format!("Version {} is available", r.version) } else { "You have the newest version".into() }; if new && !asked { self.toast(format!("Version {} is available in Settings, About", r.version), false); } self.more.release = Some(r); } Ok(None) => self.more.note_update = "Nothing has been published there yet".into(), Err(e) => if asked { self.more.note_update = e; } else { self.more.note_update.clear(); } },
            Net::Got(r) => { self.more.update_at = None; match r { Ok(p) => { self.more.update_file = Some(p); self.more.note_update = "Ready to install".into(); } Err(e) => self.more.note_update = e } }
            Net::Saved => {
                self.dl_mark();
                if self.more.dl_open && self.more.down.items().iter().all(|i| matches!(i.state(), download::State::Done | download::State::Failed(_))) {
                    self.more.dl_open = false;
                    let v = self.more.down.items();
                    let good = v.iter().filter(|i| i.state() == download::State::Done).count();
                    let bad: Vec<download::Error> = v.iter().filter_map(|i| match i.state() { download::State::Failed(e) if e != download::Error::Stopped => Some(e), _ => None }).collect();
                    match (good, bad.first()) { (_, Some(e)) => self.toast(if bad.len() == 1 { e.to_string() } else { format!("{} tracks were not downloaded. {e}", bad.len()) }, true), (0, _) => {} (1, _) => self.toast("Downloaded 1 track", false), (n, _) => self.toast(format!("Downloaded {n} tracks"), false) }
                }
            }
            Net::Place(p) => { self.set.dl_dir = Some(p); self.dl_rules(); self.save_soon(); }
            Net::Head(r) => { self.more.head_busy = None; match r { Ok(p) => self.use_head(p), Err(e) => self.toast(e, true) } }
            Net::Sent(l, b, e) => { self.more.sending = false; let (n, m) = (std::mem::take(&mut self.more.waiting.last), std::mem::take(&mut self.more.waiting.lb)); self.more.waiting = Waiting { last: l.into_iter().chain(n).collect(), lb: b.into_iter().chain(m).collect() }; self.more.note_scrobble = match e { Some(e) => format!("{e}. {} waiting.", self.more.waiting.last.len().max(self.more.waiting.lb.len())), None => "Up to date".into() }; if !self.more.shots { store::save("scrobbles.json", &self.more.waiting); } }
            Net::LastToken(r) => match r { Ok((t, u)) => { self.more.last_token = Some(t); self.more.note_scrobble = "Allow AO in your browser, then come back and press Finish".into(); open_url(&u); } Err(e) => self.more.note_scrobble = e },
            Net::LastSession(r) => match r { Ok((k, u)) => { let a = &mut self.more.accounts; a.lastfm_session = k; a.lastfm_user = u.clone(); a.lastfm_on = true; self.more.last_token = None; self.more.note_scrobble = format!("Signed in as {u}"); self.save_accounts(); } Err(e) => self.more.note_scrobble = e },
            Net::LbUser(r) => match r { Ok(u) => { self.more.accounts.lb_on = true; self.save_accounts(); self.more.note_scrobble = format!("ListenBrainz: signed in as {u}"); } Err(e) => self.more.note_scrobble = e },
            Net::Lists(v) => for (name, r) in v { match r { Ok(e) => { let (t, m) = lists::resolve(&self.lib, &e); let (a, b) = (t.len(), m.len()); let id = self.add_list(name.clone(), t, m); self.toast(if b == 0 { format!("{name}: all {a} tracks found") } else { format!("{name}: {a} found, {b} not in your library") }, false); self.go(View::Playlist(id)); } Err(e) => self.toast(format!("{name}: {e}"), true) } },
            Net::Restore(p) => match self.restore(&p) { Ok(()) => self.toast("Settings and playlists restored", false), Err(e) => self.toast(e, true) },
            Net::Backup(p) => { let r = serde_json::to_vec_pretty(&self.backup()).map_err(|e| e.to_string()).and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string())); match r { Ok(()) => self.toast("Backup saved. Passwords and keys are not in it.", false), Err(e) => self.toast(e, true) } }
            Net::Avatar(k) => if k != 0 { let m = self.more.profiles.me_mut(); m.kind = 2; m.image = k; self.more.profiles.save(); } else { self.toast("That picture could not be read", true); },
            Net::SaveList(id, p) => if let Some(l) = self.user.playlists.iter().find(|l| l.id == id).cloned() { let t: Vec<&Track> = l.tracks.iter().filter_map(|i| self.lib.get(*i)).collect(); match lists::write(&p, &l.name, &t) { Ok(()) => self.toast(format!("Saved {}", l.name), false), Err(e) => self.toast(e, true) } },
            Net::SaveEq(p) => { let t = ao_dsp::eq::export_autoeq(self.set.dsp().preamp_db, &self.set.eq_bands()); match std::fs::write(p, t) { Ok(()) => self.toast("Equalizer saved", false), Err(e) => self.toast(e.to_string(), true) } }
            Net::OpenUrl(u) => open_url(&u),
        }
    }

    pub fn chosen(&mut self, what: Pick, i: usize) {
        match what {
            Pick::Sort(t) => { if self.set.sort[t] == i { self.set.desc[t] = !self.set.desc[t]; } else { self.set.sort[t] = i; self.set.desc[t] = false; } self.shown.0.0 = 99; }
            Pick::BandKind(b) => if let Some(b) = self.set.bands.get_mut(b) { b.kind = i as u8; self.set.eq_name = "Custom".into(); self.dsp_changed(); },
            Pick::BandCh(b) => if let Some(b) = self.set.bands.get_mut(b) { b.ch = i as u8; self.set.eq_name = "Custom".into(); self.dsp_changed(); },
            Pick::Country => { self.set.country = COUNTRIES[i].0.into(); self.more.charts_at = None; self.more.charts.clear(); self.load_charts(); }
            Pick::Sleep => self.set_sleep(i),
            Pick::Export(_) | Pick::Server(_) => {}
        }
        self.save_soon();
    }
    pub fn set_sleep(&mut self, i: usize) {
        if self.more.sleep.is_some() { self.engine.set_volume(taper(self.set.volume)); }
        self.more.sleep = match i { 1..=5 => { let m = [15, 30, 45, 60, 90][i - 1]; Some(Sleep::At(Instant::now() + Duration::from_secs(m as u64 * 60), m)) } 6 => Some(Sleep::Track), _ => None };
        self.send_next();
        self.toast(match self.more.sleep { Some(Sleep::At(_, m)) => format!("Music fades out in {m} minutes"), Some(Sleep::Track) => "Stops after this track".into(), None => "Sleep timer off".into() }, false);
    }
    pub fn rate(&mut self, id: TrackId, half: u8) { if half == 0 || self.user.ratings.get(&id) == Some(&half) { self.user.ratings.remove(&id); } else { self.user.ratings.insert(id, half); } self.save_soon(); }
    pub fn key_for(&self, action: &str) -> String { self.set.keys.get(action).cloned().unwrap_or_else(|| ACTIONS.iter().find(|a| a.0 == action).map(|a| a.2.to_string()).unwrap_or_default()) }
}
pub const SLEEP: [&str; 7] = ["Off", "15 minutes", "30 minutes", "45 minutes", "1 hour", "1 hour 30", "End of this track"];
fn heard(t: &Track, at: u64) -> Heard { Heard { title: t.title.clone(), artist: ao_library::primary_artist(&t.artist), album: if t.album == t.title { String::new() } else { t.album.clone() }, album_artist: t.album_artist.clone(), no: t.track_no, secs: t.secs as u32, at } }
/// Who made AO, and where it lives.
pub const MAKER: &str = "Hydra";
pub const REPO: &str = "hydrainnit/aural-overdrive";
pub const SITE: &str = "https://hydrainnit.github.io/aural-overdrive/";
/// The licence of every component, from the file that ships with the app.
pub fn open_licences() { if std::env::var_os("AO_FUZZ").is_some() { return; }
    let f = std::env::current_exe().ok().and_then(|e| { let d = e.parent()?; [d.join("../Resources/Licences.html"), d.join("Licences.html")].into_iter().find(|p| p.is_file()) }).and_then(|p| p.canonicalize().ok());
    match f {
        #[cfg(target_os = "macos")]
        Some(p) => { let _ = std::process::Command::new("open").arg(p).spawn(); }
        #[cfg(windows)]
        Some(p) => { let _ = std::process::Command::new("explorer").arg(p.to_string_lossy().trim_start_matches(r"\\?\")).spawn(); }
        _ => open_url(&format!("https://github.com/{REPO}/blob/main/assets/Licences.html")),
    }
}
pub fn open_url(u: &str) { if std::env::var_os("AO_FUZZ").is_some() { return; }
    if !u.starts_with("https://") && !u.starts_with("http://") { return; }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(u).spawn();
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", u]).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(u).spawn();
}
