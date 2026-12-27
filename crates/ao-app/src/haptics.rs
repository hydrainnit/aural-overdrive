//! Beats you can feel: taps the Force Touch trackpad in time with the music. Mac only.
//!
//! The player holds audio that has not been heard yet. A small thread finds the beats in that stretch first,
//! then taps on the audio clock, so the feeling lands with the sound instead of after it.
use ao_engine::Feed;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, sync::{atomic::{AtomicBool, AtomicU32, Ordering::*}, Arc}, time::{Duration, Instant}};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feel { pub on: bool, /** 0 bass, 1 mids, 2 treble, 3 everything */ pub band: u8, /** 0 light, 1 medium, 2 strong */ pub power: u8, /** 0 only the biggest beats, 1 every little one */ pub sens: f32, /** ms, later is positive */ pub shift: i32 }
impl Default for Feel { fn default() -> Self { Feel { on: false, band: 0, power: 1, sens: 0.5, shift: 0 } } }

// ---- finding beats

/// Two second-order filters in a row: everything below and above the band falls away.
#[derive(Clone, Copy, Default)]
struct Cut { c: [f32; 5], z: [f32; 2] }
impl Cut {
    fn new(f: f32, rate: f32, high: bool) -> Cut {
        let w = std::f32::consts::TAU * (f / rate).min(0.45);
        let (cos, al) = (w.cos(), w.sin() * std::f32::consts::FRAC_1_SQRT_2);
        let (a0, m) = (1.0 + al, if high { 1.0 + cos } else { 1.0 - cos });
        Cut { c: [m / 2.0 / a0, if high { -m } else { m } / a0, m / 2.0 / a0, -2.0 * cos / a0, (1.0 - al) / a0], z: [0.0; 2] }
    }
    fn run(&mut self, x: f32) -> f32 { let c = &self.c; let y = c[0] * x + self.z[0]; self.z[0] = c[1] * x - c[3] * y + self.z[1]; self.z[1] = c[2] * x - c[4] * y; y }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit { pub frame: u64, pub band: u8, /** 0..1, against the track's own recent beats */ pub force: f32 }

/// Steps are 5 ms. A beat is a jump in one band's loudness over the last 40 ms that stands out from the recent ones.
struct Band { id: u8, lo: Cut, hi: Cut, win: usize, gap: u64, e: VecDeque<f32>, db: VecDeque<f32>, rise: VecDeque<f32>, top: f32, loud: f32, step: u64, last: Option<u64> }
impl Band {
    fn new(id: u8, rate: f32) -> Band {
        let (lo, hi, win, gap) = [(30.0, 130.0, 4, 26), (300.0, 2500.0, 2, 22), (5000.0, 14000.0, 2, 18)][id as usize];
        Band { id, lo: Cut::new(lo, rate, true), hi: Cut::new(hi, rate, false), win, gap, e: VecDeque::new(), db: VecDeque::new(), rise: VecDeque::new(), top: 6.0, loud: -60.0, step: 0, last: None }
    }
    /// One step of audio in; a beat comes out two steps after its sharpest moment. Returns (steps ago, force).
    fn push(&mut self, x: &[f32], sens: f32) -> Option<(u64, f32)> {
        let mut e = 0.0;
        for x in x { let y = self.hi.run(self.lo.run(*x)); e += y * y; }
        self.step += 1;
        self.e.push_back(e / x.len().max(1) as f32); if self.e.len() > self.win { self.e.pop_front(); }
        let db = 10.0 * (self.e.iter().sum::<f32>() / self.win as f32).max(1e-9).log10();
        // Against the loudest of the 40 ms before the window, so ripple and held notes stay flat.
        let skip = self.win; let n = self.db.len();
        let was = self.db.iter().take(n.saturating_sub(skip - 1)).copied().fold(-90.0, f32::max);
        self.db.push_back(db); if self.db.len() > 8 + skip { self.db.pop_front(); }
        self.loud = if db > self.loud { db } else { self.loud - 0.02 };
        // From near silence any sound is a huge jump; it counts as no more than a strong beat.
        self.rise.push_back((db - was.max(self.loud - 24.0)).max(0.0)); if self.rise.len() > 5 { self.rise.pop_front(); }
        self.top = (self.top * 0.9988).max(3.0);
        if self.rise.len() < 5 { return None; }
        let r = self.rise[2];
        let peak = r > self.rise[0] && r > self.rise[1] && r >= self.rise[3] && r >= self.rise[4];
        let need = (5.5 - 4.0 * sens).max(self.top * (0.72 - 0.5 * sens));
        if !peak || r < need || self.loud < -55.0 || db < self.loud - 22.0 { return None; }
        if self.last.is_some_and(|l| self.step - l < self.gap) { return None; }
        self.last = Some(self.step); self.top = self.top.max(r);
        Some((2 + self.win as u64 / 2, (r / self.top).clamp(0.0, 1.0)))
    }
}
pub struct Finder { rate: u32, step: usize, bands: Vec<Band>, mono: Vec<f32>, pub at: u64 }
impl Finder {
    pub fn new(rate: u32, at: u64) -> Finder { Finder { rate, step: (rate as usize / 200).max(1), bands: (0..3).map(|i| Band::new(i, rate as f32)).collect(), mono: vec![], at } }
    /// Exactly one step of interleaved stereo, starting at `at`.
    fn feed(&mut self, x: &[f32], f: &Feel, out: &mut Vec<Hit>) {
        self.mono.clear(); self.mono.extend(x.chunks_exact(2).map(|x| (x[0] + x[1]) * 0.5));
        self.at += self.step as u64;
        for b in &mut self.bands { if f.band == 3 || f.band == b.id { if let Some((ago, force)) = b.push(&self.mono, f.sens) { out.push(Hit { frame: self.at.saturating_sub(ago * self.step as u64), band: b.id, force }); } } }
    }
}
/// Which tap a beat gets: 0 light, 1 medium, 2 strong. Treble stays a tick, bass has the weight.
fn weight(h: &Hit, f: &Feel) -> u8 { let w = f.power as i32 + if h.force > 0.7 { 0 } else { -1 } + if f.band == 3 { [0, -1, -2][h.band as usize] } else { 0 }; w.clamp(0, 2) as u8 }

// ---- tapping

/// macOS has no public way to tap the trackpad with a chosen strength, so this uses the system's own trackpad library,
/// found at run time. If Apple ever changes it, haptics turn themselves off and nothing else is affected.
mod pad {
    use std::ffi::{c_char, c_int, c_void};
    type Ref = *const c_void;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" { fn CFRelease(x: Ref); fn CFArrayGetCount(a: Ref) -> isize; fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref; }
    extern "C" { fn dlopen(p: *const c_char, f: c_int) -> *mut c_void; fn dlsym(h: *mut c_void, n: *const c_char) -> *mut c_void; }
    pub struct Pads { v: Vec<Ref>, act: unsafe extern "C" fn(Ref, i32, u32, f32, f32) -> i32, close: unsafe extern "C" fn(Ref) -> i32 }
    // SAFETY: made, used and released by one thread at a time.
    unsafe impl Send for Pads {}
    impl Pads {
        /// Every trackpad that can tap: the built-in one and any Magic Trackpad.
        pub fn open() -> Option<Pads> {
            // SAFETY: each symbol is checked before use, and the signatures match the library's.
            unsafe {
                let h = dlopen(c"/System/Library/PrivateFrameworks/MultitouchSupport.framework/MultitouchSupport".as_ptr(), 2);
                if h.is_null() { return None; }
                let f = |n: &std::ffi::CStr| { let p = dlsym(h, n.as_ptr()); (!p.is_null()).then_some(p) };
                let list: unsafe extern "C" fn() -> Ref = std::mem::transmute(f(c"MTDeviceCreateList")?);
                let id: unsafe extern "C" fn(Ref, *mut u64) -> i32 = std::mem::transmute(f(c"MTDeviceGetDeviceID")?);
                let make: unsafe extern "C" fn(u64) -> Ref = std::mem::transmute(f(c"MTActuatorCreateFromDeviceID")?);
                let open: unsafe extern "C" fn(Ref) -> i32 = std::mem::transmute(f(c"MTActuatorOpen")?);
                let mut p = Pads { v: vec![], act: std::mem::transmute(f(c"MTActuatorActuate")?), close: std::mem::transmute(f(c"MTActuatorClose")?) };
                let a = list();
                if a.is_null() { return None; }
                for i in 0..CFArrayGetCount(a) {
                    let mut n = 0u64;
                    if id(CFArrayGetValueAtIndex(a, i), &mut n) != 0 { continue; }
                    let t = make(n);
                    if t.is_null() { continue; }
                    if open(t) == 0 { p.v.push(t); } else { CFRelease(t); }
                }
                CFRelease(a);
                (!p.v.is_empty()).then_some(p)
            }
        }
        /// False when a trackpad has gone away.
        pub fn tap(&self, weight: u8) -> bool { let id = [3, 4, 6][weight.min(2) as usize]; self.v.iter().fold(true, |ok, t| unsafe { (self.act)(*t, id, 0, 0.0, 2.0) == 0 } && ok) }
    }
    impl Drop for Pads { fn drop(&mut self) { for t in &self.v { unsafe { (self.close)(*t); CFRelease(*t); } } } }
}

/// From asking for a tap to feeling it.
const LEAD_MS: i64 = 6;
/// Beats closer together than this blur into a buzz.
const APART: Duration = Duration::from_millis(65);

pub struct Haptics { feel: Arc<Mutex<Feel>>, run: Arc<AtomicBool>, try_it: Arc<AtomicBool>, /** taps so far, for the interface to follow */ pub taps: Arc<[AtomicU32; 3]>, pub ready: Arc<AtomicBool> }
impl Haptics {
    pub fn start(feed: Feed, feel: Feel) -> Haptics {
        let h = Haptics { feel: Arc::new(Mutex::new(feel)), run: Arc::new(true.into()), try_it: Default::default(), taps: Default::default(), ready: Arc::new(true.into()) };
        let (cfg, run, try_it, taps, ready) = (h.feel.clone(), h.run.clone(), h.try_it.clone(), h.taps.clone(), h.ready.clone());
        let _ = std::thread::Builder::new().name("ao-haptics".into()).spawn(move || {
            let (mut pads, mut looked) = (pad::Pads::open(), Instant::now());
            ready.store(pads.is_some(), Relaxed);
            follow(&feed, &cfg, &run, &try_it, |w, band| {
                if let Some(b) = band { taps[b as usize].fetch_add(1, Relaxed); }
                // After sleep, or when a Magic Trackpad comes and goes, look again.
                if !pads.as_ref().is_some_and(|p| p.tap(w)) && looked.elapsed() > Duration::from_secs(2) { looked = Instant::now(); pads = None; pads = pad::Pads::open(); ready.store(pads.is_some(), Relaxed); }
            });
        });
        h
    }
    pub fn set(&self, f: Feel) { *self.feel.lock() = f; }
    pub fn try_it(&self) { self.try_it.store(true, Relaxed); }
}
impl Drop for Haptics { fn drop(&mut self) { self.run.store(false, Relaxed); } }

fn follow(feed: &Feed, cfg: &Mutex<Feel>, run: &AtomicBool, try_it: &AtomicBool, mut tap: impl FnMut(u8, Option<u8>)) {
    let mut find: Option<Finder> = None;
    let (mut buf, mut due, mut new): (Vec<f32>, VecDeque<Hit>, Vec<Hit>) = Default::default();
    let mut was = (0u64, Feel::default());
    let mut last = Instant::now() - APART;
    while run.load(Relaxed) {
        let f = *cfg.lock();
        if try_it.swap(false, Relaxed) { for w in [0, 1, 2, f.power] { tap(w, None); std::thread::sleep(Duration::from_millis(260)); } }
        let (rate, now, playing) = feed.heard();
        if !playing { find = None; due.clear(); std::thread::sleep(Duration::from_millis(30)); continue; }
        let r = rate.max(8000) as i64;
        // A new track, a seek or another output rate: start again, with a little of the past to judge by.
        let lost = match &find { Some(x) => x.rate != rate || now + (rate as u64) < was.0 || now > x.at || was.1.band != f.band, None => true };
        if lost { due.clear(); find = Some(Finder::new(rate, now.saturating_sub((rate as u64 / 2).min(24_000)))); }
        was = (now, f);
        let x = find.as_mut().unwrap();
        let until = (now + (r * 250 / 1000) as u64).min(feed.ready());
        buf.resize(x.step * 2, 0.0);
        while x.at + x.step as u64 <= until { feed.read(x.at + x.step as u64, &mut buf); x.feed(&buf, &f, &mut new); }
        due.extend(new.drain(..)); due.make_contiguous().sort_by_key(|h| h.frame);
        // How long until each beat is heard, less the time a tap takes to be felt.
        let ms = |h: &Hit| (h.frame as i64 - now as i64) * 1000 / r + f.shift as i64 - LEAD_MS;
        while let Some(h) = due.front().copied() {
            let t = ms(&h);
            if t > 0 { break; }
            due.pop_front();
            // Too late to belong to the sound, or about to be covered by a heavier beat.
            if t < -35 || last.elapsed() < APART || due.iter().any(|n| n.band < h.band && ms(n) < 45) { continue; }
            last = Instant::now();
            tap(weight(&h, &f), Some(h.band));
        }
        let wait = due.front().map(|h| ms(h).clamp(1, 8)).unwrap_or(8);
        std::thread::sleep(Duration::from_millis(wait as u64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: u32 = 44_100;
    /// Drums at known moments over a held bass note and noise: (seconds, band).
    fn song(secs: f32, hits: &[(f32, u8)]) -> Vec<f32> {
        let mut s = 7u32; let mut noise = || { s ^= s << 13; s ^= s >> 17; s ^= s << 5; s as f32 / u32::MAX as f32 * 2.0 - 1.0 };
        let mut v: Vec<f32> = (0..(secs * R as f32) as usize).map(|i| { let t = i as f32 / R as f32; (t * 55.0 * std::f32::consts::TAU).sin() * 0.05 + noise() * 0.004 }).collect();
        for (at, b) in hits { let from = (at * R as f32) as usize; for i in 0..R as usize / 6 { let Some(x) = v.get_mut(from + i) else { break }; let t = i as f32 / R as f32;
            *x += match b { 0 => (t * std::f32::consts::TAU * 60.0 + 3.0 * (1.0 - (-t * 40.0).exp())).sin() * (-t * 18.0).exp() * 0.6, 1 => (t * std::f32::consts::TAU * 700.0).sin() * (-t * 25.0).exp() * 0.3, _ => noise() * (-t * 60.0).exp() * 0.25 }; } }
        v.iter().flat_map(|x| [*x, *x]).collect()
    }
    fn find(x: &[f32], f: Feel) -> Vec<Hit> { let mut d = Finder::new(R, 0); let mut o = vec![]; for c in x.chunks_exact(d.step * 2) { d.feed(c, &f, &mut o); } o }

    #[test]
    fn beats_are_found_where_they_are() {
        let hits: Vec<(f32, u8)> = (0..16).flat_map(|i| { let t = 0.5 + i as f32 * 0.5; [(t, 0), (t + 0.25, 2)] }).chain((0..8).map(|i| (1.12 + i as f32, 1))).collect();
        let x = song(9.0, &hits);
        for band in 0..3u8 {
            let want: Vec<f32> = hits.iter().filter(|h| h.1 == band).map(|h| h.0).collect();
            let got: Vec<f32> = find(&x, Feel { band, ..Default::default() }).iter().map(|h| h.frame as f32 / R as f32).collect();
            for w in &want { assert!(got.iter().any(|g| (g - w).abs() < 0.015), "band {band}: nothing at {w}: {got:?}"); }
// A kick's click has some mids in it, so bands may share a drum, but every beat found must be a real one, found once.
            for g in &got { assert!(hits.iter().any(|h| (g - h.0).abs() < 0.015), "band {band}: nothing is played at {g}"); }
            assert!(got.len() <= hits.len() && (band != 0 || got.len() == want.len()), "band {band}: {got:?}");
        }
        assert!(find(&song(6.0, &[]), Feel { band: 3, sens: 1.0, ..Default::default() }).len() <= 3, "held notes and hiss are not beats");
        assert!(find(&vec![0.0; R as usize * 4], Feel { band: 3, sens: 1.0, ..Default::default() }).is_empty());
    }
    #[test]
    fn taps_land_with_the_sound() {
        let hits: Vec<(f32, u8)> = (0..8).map(|i| (1.0 + i as f32 * 0.4, 0)).collect();
        let x = song(4.6, &hits);
        let p = std::env::temp_dir().join(format!("ao-haptics-{}.wav", std::process::id()));
        let mut b = vec![]; let n = (x.len() * 2) as u32;
        b.extend(b"RIFF"); b.extend((36 + n).to_le_bytes()); b.extend(b"WAVEfmt "); b.extend(16u32.to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend(2u16.to_le_bytes()); b.extend(R.to_le_bytes()); b.extend((R * 4).to_le_bytes()); b.extend(4u16.to_le_bytes()); b.extend(16u16.to_le_bytes()); b.extend(b"data"); b.extend(n.to_le_bytes());
        b.extend(x.iter().flat_map(|x| ((x * 32000.0) as i16).to_le_bytes()));
        std::fs::write(&p, b).unwrap();
        let e = ao_engine::Engine::with_backend(Default::default(), Box::new(ao_engine::output::silent::Silent));
        e.play(ao_engine::TrackSpec { token: 1, path: p.clone(), gain: Default::default() }, 0.0);
        let (run, got) = (Arc::new(AtomicBool::new(true)), Arc::new(Mutex::new(vec![])));
        let (feed, r, g) = (e.feed(), run.clone(), got.clone());
        let j = std::thread::spawn(move || { let c = feed.clone(); follow(&feed, &Mutex::new(Feel { on: true, ..Default::default() }), &r, &AtomicBool::new(false), |_, _| g.lock().push(c.heard().1 as f32 / R as f32)); });
        std::thread::sleep(Duration::from_millis(4700));
        run.store(false, Relaxed); j.join().unwrap(); let _ = std::fs::remove_file(p);
        let got = got.lock().clone();
        // GitHub's shared machines can stall for longer than a tap may be late, and late taps are dropped on purpose.
        let shared = std::env::var_os("CI").is_some();
        assert!(got.len() == hits.len() || shared && (3..hits.len()).contains(&got.len()), "{got:?}");
        for g in &got { let off = hits.iter().map(|h| (g + LEAD_MS as f32 / 1000.0 - h.0).abs()).fold(9.0, f32::min); assert!(off < if shared { 0.06 } else { 0.022 }, "{g}: {got:?}"); }
    }
    /// Taps the real trackpad for eight seconds: `AO_FILES=a.flac cargo test real_pad -- --nocapture --ignored`
    #[test]
    #[ignore]
    fn real_pad() {
        let e = ao_engine::Engine::with_backend(Default::default(), Box::new(ao_engine::output::silent::Silent));
        e.play(ao_engine::TrackSpec { token: 1, path: std::env::var("AO_FILES").unwrap().split(':').next().unwrap().into(), gain: Default::default() }, 60.0);
        let h = Haptics::start(e.feed(), Feel { on: true, band: 3, ..Default::default() });
        std::thread::sleep(Duration::from_secs(4));
        // A jump must not stop it, and a pause must.
        e.seek(90.0); std::thread::sleep(Duration::from_secs(4));
        let n = |h: &Haptics| h.taps.iter().map(|t| t.load(Relaxed)).sum::<u32>();
        let t = n(&h); println!("PAD ready {} taps {:?}", h.ready.load(Relaxed), h.taps);
        e.pause(); std::thread::sleep(Duration::from_millis(400)); let p = n(&h); std::thread::sleep(Duration::from_millis(900));
        assert!(h.ready.load(Relaxed) && t > 8 && n(&h) == p);
        assert!(pad::Pads::open().is_some_and(|p| p.tap(0)));
    }
    /// `AO_FILES=a.flac:b.flac cargo test real_music -- --nocapture --ignored`
    #[test]
    #[ignore]
    fn real_music() {
        for p in std::env::var("AO_FILES").unwrap().split(':') {
            let mut s = ao_engine::source::open(std::path::Path::new(p), false).unwrap(); let r = s.info().rate; let mut v = vec![];
            let _ = s.seek(r as u64 * 60); while v.len() < r as usize * 2 * 30 && s.next(&mut v).unwrap() {}
            let line: Vec<String> = [(0, 0.5), (1, 0.5), (2, 0.5), (0, 0.0), (0, 1.0)].iter().map(|(band, sens)| { let mut d = Finder::new(r, 0); let mut o = vec![]; let f = Feel { band: *band, sens: *sens, ..Default::default() }; for c in v.chunks_exact(d.step * 2) { d.feed(c, &f, &mut o); }
                // Share of gaps that sit on one steady pulse.
                let t: Vec<f64> = o.iter().map(|h| h.frame as f64 / r as f64).collect();
                let best = (300..750).map(|p| { let p = p as f64 / 1000.0 / 2.0; let (mut c, mut s) = (0.0, 0.0); for x in &t { let a = x / p * std::f64::consts::TAU; c += a.cos(); s += a.sin(); } ((c * c + s * s).sqrt() / t.len().max(1) as f64, p) }).fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a });
                format!("{:.1}/s {:.0}%", o.len() as f64 / (v.len() as f64 / 2.0 / r as f64), best.0 * 100.0) }).collect();
            println!("{:<44} bass {:<10} mids {:<10} treble {:<10} bass least {:<10} most {}", std::path::Path::new(p).file_stem().unwrap().to_string_lossy().chars().take(42).collect::<String>(), line[0], line[1], line[2], line[3], line[4]);
        }
    }
}
