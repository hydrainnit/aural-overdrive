use crate::{clock_ns, output::{self, Backend, DeviceInfo, OutputInfo, OutputMode, Request, Stream}, render::{DspSettings, Renderer, Shared}, ring::Wide, room::{self, Room, Space}, signal::{self, SignalPath}, source::{self, Source, SourceInfo}};
use ao_dsp::{db_to_gain, gain_to_db, resample::Resampler};
use crossbeam_channel::{unbounded, Receiver, RecvTimeoutError, Sender};
use parking_lot::Mutex;
use std::{collections::VecDeque, path::PathBuf, sync::{atomic::Ordering::*, Arc}, thread::JoinHandle, time::{Duration, Instant}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Normalization { Off, Track, Album }

/// Gains in dB, peaks linear (1.0 = full scale).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReplayGain { pub track_gain: Option<f64>, pub track_peak: Option<f64>, pub album_gain: Option<f64>, pub album_peak: Option<f64> }

/// `token` identifies one queue entry, so the same file can appear twice.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackSpec { pub token: u64, pub path: PathBuf, pub gain: ReplayGain }

#[derive(Clone, Debug, PartialEq)]
pub struct EngineConfig { pub device: Option<String>, pub mode: OutputMode, pub normalization: Normalization, /** added to every ReplayGain value, in dB */ pub gain_offset: f64, pub dop: bool, pub space: Space, /** pause and resume fade in ms */ pub fade_ms: u32 }
impl Default for EngineConfig {
    fn default() -> Self { EngineConfig { device: None, mode: if cfg!(target_os = "macos") { OutputMode::MatchRate } else { OutputMode::Shared }, normalization: Normalization::Off, gain_offset: 0.0, dop: false, space: Space::default(), fade_ms: 12 } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayState { Stopped, Playing, Paused }

#[derive(Clone, Debug)]
pub enum Event {
    /// This entry is now audible.
    Started(u64),
    /// Playback ran out: nothing was queued after the last track.
    Finished,
    Failed { token: u64, error: String },
    OutputError(String),
    OutputLost(String),
}

#[derive(Clone, Copy, Debug)]
pub struct Now { pub token: Option<u64>, pub secs: f64, pub duration: f64, pub state: PlayState, /** absolute ring frame being heard */ pub frame: u64, pub rate: u32 }

#[derive(Clone, Default)]
pub struct Status { pub path: Option<SignalPath>, pub devices: Vec<DeviceInfo> }

enum Cmd { Play(TrackSpec, f64, bool), Next(Option<TrackSpec>), Pause, Resume, Seek(f64), Stop, Config(EngineConfig), Refresh, Quit }

#[derive(Clone)]
struct Marker { start: u64, token: u64, offset: f64, info: SourceInfo, gain_db: f64, room: Vec<String>, announced: bool }

struct Common { sh: Arc<Shared>, markers: Mutex<VecDeque<Marker>>, state: Mutex<PlayState>, out: Mutex<Option<OutputInfo>>, devices: Mutex<Vec<DeviceInfo>>, norm: Mutex<Normalization> }

/// Handle to the audio engine. All calls return immediately.
/// The decoded audio around the moment being heard, including what comes next, for another thread to follow.
#[cfg(target_os = "macos")]
#[derive(Clone)]
pub struct Feed(Arc<Common>);
#[cfg(target_os = "macos")]
impl Feed {
    /// Sample rate, the frame being heard, and whether anything is playing.
    pub fn heard(&self) -> (u32, u64, bool) { let (r, f) = self.0.audible(); (r, f, *self.0.state.lock() == PlayState::Playing) }
    /// The end of what is decoded.
    pub fn ready(&self) -> u64 { self.0.sh.ring.written() }
    /// Interleaved stereo ending at `end`.
    pub fn read(&self, end: u64, out: &mut [f32]) { self.0.sh.ring.peek(end, out); }
}

pub struct Engine { tx: Sender<Cmd>, pub events: Receiver<Event>, c: Arc<Common>, join: Option<JoinHandle<()>> }

impl Engine {
    pub fn new(cfg: EngineConfig) -> Self { Self::with_backend(cfg, output::system()) }
    pub fn with_backend(cfg: EngineConfig, backend: Box<dyn Backend>) -> Self {
        let (tx, rx) = unbounded();
        let (etx, events) = unbounded();
        let c = Arc::new(Common { sh: Arc::new(Shared::new()), markers: Mutex::default(), state: Mutex::new(PlayState::Stopped), out: Mutex::default(), devices: Mutex::default(), norm: Mutex::new(cfg.normalization) });
        let w = Worker { rx, etx, c: c.clone(), backend, cfg, stream: None, wide: None, room: None, wchunk: vec![], cur: None, next: None, spec: None, chunk: Vec::with_capacity(65536), paused_at: None, polled: Instant::now(), default_id: None, want: 0 };
        let join = std::thread::Builder::new().name("ao-engine".into()).spawn(move || w.run()).expect("engine thread");
        Engine { tx, events, c, join: Some(join) }
    }
    fn send(&self, c: Cmd) { let _ = self.tx.send(c); }
    pub fn play(&self, t: TrackSpec, at: f64) { self.send(Cmd::Play(t, at, false)); }
    /// Load a track without starting it (restoring the last session).
    pub fn cue(&self, t: TrackSpec, at: f64) { self.send(Cmd::Play(t, at, true)); }
    /// What follows the current track. Decoded ahead for gapless playback; may be changed at any time.
    pub fn set_next(&self, t: Option<TrackSpec>) { self.send(Cmd::Next(t)); }
    pub fn pause(&self) { self.send(Cmd::Pause); }
    pub fn resume(&self) { self.send(Cmd::Resume); }
    pub fn seek(&self, secs: f64) { self.send(Cmd::Seek(secs)); }
    pub fn stop(&self) { self.send(Cmd::Stop); }
    pub fn configure(&self, c: EngineConfig) { self.send(Cmd::Config(c)); }
    pub fn refresh_devices(&self) { self.send(Cmd::Refresh); }
    pub fn set_volume(&self, v: f32) { self.c.sh.volume.store(v.clamp(0.0, 1.0).to_bits(), Relaxed); }
    pub fn volume(&self) -> f32 { self.c.sh.volume() }
    pub fn set_dsp(&self, d: DspSettings) { self.c.sh.set_dsp(d); }
    /// Delay the system does not know about, such as a wireless link. Moves the picture, never the sound.
    pub fn set_lag(&self, ms: i32) { self.c.sh.lag_ms.store(ms, Relaxed); }
    pub fn underruns(&self) -> u32 { self.c.sh.underruns.load(Relaxed) }
    /// Clipped samples since the last call.
    pub fn take_clipped(&self) -> u32 { self.c.sh.clipped.swap(0, Relaxed) }

    pub fn now(&self) -> Now {
        let state = *self.c.state.lock();
        let (rate, frame) = self.c.audible();
        let m = self.c.markers.lock();
        match m.iter().rev().find(|x| x.start <= frame).or(m.front()) {
            Some(x) => Now { token: Some(x.token), secs: x.offset + frame.saturating_sub(x.start) as f64 / rate.max(1) as f64, duration: x.info.secs(), state, frame, rate },
            None => Now { token: None, secs: 0.0, duration: 0.0, state, frame, rate },
        }
    }
    /// The interleaved stereo frames that end at what is being heard right now.
    pub fn scope(&self, out: &mut [f32]) { let (_, f) = self.c.audible(); self.c.sh.ring.peek(f, out); }
    #[cfg(target_os = "macos")]
    pub fn feed(&self) -> Feed { Feed(self.c.clone()) }
    pub fn status(&self) -> Status {
        let (_, frame) = self.c.audible();
        let m = self.c.markers.lock().iter().rev().find(|x| x.start <= frame).cloned();
        let out = self.c.out.lock().clone();
        let path = m.zip(out).map(|(m, o)| signal::describe(&m.info, &o, &self.c.sh.dsp(), self.c.sh.volume(), *self.c.norm.lock(), m.gain_db, &m.room));
        Status { path, devices: self.c.devices.lock().clone() }
    }
}
impl Drop for Engine { fn drop(&mut self) { self.send(Cmd::Quit); if let Some(j) = self.join.take() { let _ = j.join(); } } }

impl Common {
    /// (output rate, absolute frame at the listener's ears)
    fn audible(&self) -> (u32, u64) {
        let (rate, lat) = self.out.lock().as_ref().map(|o| (o.rate, (o.latency_frames as i64 + self.sh.lag_ms.load(Relaxed) as i64 * o.rate as i64 / 1000).max(0) as u64)).unwrap_or((44100, 0));
        let read = self.sh.ring.read_pos();
        if !self.sh.playing.load(Relaxed) { return (rate, read); }
        let (f, t) = self.sh.callback_mark();
        let run = clock_ns().saturating_sub(t).min(200_000_000) * rate as u64 / 1_000_000_000;
        let first = self.markers.lock().front().map(|m| m.start).unwrap_or(0);
        (rate, (f + run).saturating_sub(lat).clamp(first.min(read), read))
    }
}

/// One resampler per pair of channels.
struct Rs { w: usize, r: Vec<Resampler> }
impl Rs {
    fn new(from: u32, to: u32, w: usize) -> Self { Rs { w, r: (0..w.div_ceil(2)).map(|_| Resampler::new(from, to)).collect() } }
    fn reset(&mut self) { for r in &mut self.r { r.reset(); } }
    fn run(&mut self, x: &[f32], out: &mut Vec<f32>, end: bool) {
        if self.w == 2 { self.r[0].process(x, out); if end { self.r[0].flush(out); } return; }
        let w = self.w;
        let parts: Vec<Vec<f32>> = self.r.iter_mut().enumerate().map(|(k, r)| {
            let two = k * 2 + 1 < w;
            let p: Vec<f32> = x.chunks_exact(w).flat_map(|f| [f[k * 2], if two { f[k * 2 + 1] } else { 0.0 }]).collect();
            let mut o = Vec::new(); r.process(&p, &mut o); if end { r.flush(&mut o); } o
        }).collect();
        for i in 0..parts[0].len() / 2 { for c in 0..w { out.push(parts[c / 2][i * 2 + c % 2]); } }
    }
}
struct Deck { spec: TrackSpec, src: Box<dyn Source>, rs: Option<Rs>, gain: f64, gain_db: f64, done: bool }

struct Worker {
    rx: Receiver<Cmd>, etx: Sender<Event>, c: Arc<Common>, backend: Box<dyn Backend>, cfg: EngineConfig,
    stream: Option<Box<dyn Stream>>, wide: Option<Arc<Wide>>, room: Option<Room>, wchunk: Vec<f32>, cur: Option<Deck>, next: Option<TrackSpec>,
    /// What to reload after a device change.
    spec: Option<TrackSpec>,
    chunk: Vec<f32>, paused_at: Option<Instant>, polled: Instant, default_id: Option<String>,
    /// Rate last asked of the device, which may have settled on another.
    want: u32,
}

impl Worker {
    fn emit(&self, e: Event) { let _ = self.etx.send(e); }
    fn state(&self) -> PlayState { *self.c.state.lock() }

    fn run(mut self) {
        *self.c.devices.lock() = self.backend.devices();
        self.default_id = self.backend.default_id();
        loop {
            let busy = self.fill();
            self.announce();
            self.watch_device();
            let wait = if busy { Duration::ZERO } else if self.state() == PlayState::Playing { Duration::from_millis(40) } else { Duration::from_millis(500) };
            match self.rx.recv_timeout(wait) {
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => { self.fade_out(12); return; }
                Ok(c) => self.handle(c),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn handle(&mut self, c: Cmd) {
        match c {
            Cmd::Play(t, at, cue) => {
                // Collapse rapid skipping: only the newest request matters.
                let (mut t, mut at, mut cue) = (t, at, cue);
                let mut rest = Vec::new();
                while let Ok(c) = self.rx.try_recv() { match c { Cmd::Play(a, b, q) => { t = a; at = b; cue = q; rest.clear(); } o => rest.push(o) } }
                self.load(t, at, !cue);
                for c in rest { self.handle(c); }
            }
            Cmd::Next(t) => self.requeue(t),
            Cmd::Pause => {
                if self.state() == PlayState::Playing { *self.c.state.lock() = PlayState::Paused; self.paused_at = Some(Instant::now()); self.fade_out(self.cfg.fade_ms); }
            }
            Cmd::Resume => match (self.state(), self.stream.is_some()) {
                (PlayState::Paused, true) => { self.fade_out(12); self.start_with(self.cfg.fade_ms) }
                (PlayState::Paused | PlayState::Stopped, _) => if let Some(s) = self.spec.clone() { let at = if self.state() == PlayState::Paused { self.position() } else { 0.0 }; self.load(s, at, true); },
                _ => {}
            },
            Cmd::Seek(s) => {
                let playing = self.state() == PlayState::Playing;
                let Some(spec) = self.heard() else { return };
                self.fade_out(12);
                // Seeking within the deck that is still decoding avoids reopening the file.
                if self.cur.as_ref().is_some_and(|d| d.spec.token == spec.token) && self.stream.is_some() {
                    let d = self.cur.as_mut().unwrap();
                    let rate = d.src.info().rate;
                    if d.src.seek((s.max(0.0) * rate as f64) as u64).is_ok() {
                        if let Some(r) = &mut d.rs { r.reset(); }
                        d.done = false;
                        self.reset_room();
                        self.mark_start(s.max(0.0));
                        if playing { self.start(); }
                        return;
                    }
                }
                self.load(spec, s.max(0.0), playing);
            }
            Cmd::Stop => { self.fade_out(12); self.cur = None; self.next = None; self.spec = None; self.flush(); self.close(); *self.c.state.lock() = PlayState::Stopped; }
            Cmd::Config(c) => {
                if c == self.cfg { return; }
                let (was, at, spec) = (self.state(), self.position(), self.heard());
                // Room, loudness and fade settings do not need the device reopened.
                let same = c.device == self.cfg.device && c.mode == self.cfg.mode && c.dop == self.cfg.dop;
                if same && c.space == self.cfg.space && c.normalization == self.cfg.normalization && c.gain_offset == self.cfg.gain_offset { self.cfg = c; return; }
                self.fade_out(12);
                if !same { self.close(); }
                *self.c.norm.lock() = c.normalization;
                self.cfg = c;
                if let Some(s) = spec { if was != PlayState::Stopped { self.load(s, at, was == PlayState::Playing); } }
            }
            Cmd::Refresh => *self.c.devices.lock() = self.backend.devices(),
            Cmd::Quit => {}
        }
    }

    /// The entry the listener is hearing (the decoder may already be on the next one).
    fn heard(&self) -> Option<TrackSpec> {
        let (_, f) = self.c.audible();
        let tok = { let m = self.c.markers.lock(); m.iter().rev().find(|x| x.start <= f).or(m.front()).map(|x| x.token) }?;
        self.cur.as_ref().map(|d| &d.spec).into_iter().chain(&self.spec).chain(&self.next).find(|s| s.token == tok).cloned()
    }
    fn position(&self) -> f64 {
        let (r, f) = self.c.audible();
        let m = self.c.markers.lock();
        m.iter().rev().find(|x| x.start <= f).map(|x| x.offset + (f - x.start) as f64 / r as f64).unwrap_or(0.0)
    }

    /// Fade to silence and wait until the realtime thread has let go of the ring.
    fn fade_out(&self, ms: u32) {
        let sh = &self.c.sh;
        if !sh.playing.load(Acquire) && sh.idle.load(Acquire) { return; }
        sh.fade_ms.store(ms, Relaxed);
        sh.playing.store(false, Release);
        let t = Instant::now();
        // A long fade gives way as soon as something else is asked for.
        while self.stream.as_ref().is_some_and(|s| s.alive()) && !sh.idle.load(Acquire) && t.elapsed() < Duration::from_millis(400 + ms as u64) && !(ms > 100 && !self.rx.is_empty()) { std::thread::sleep(Duration::from_millis(2)); }
    }
    fn flush(&self) { self.c.sh.ring.skip_to_end(); self.c.markers.lock().clear(); }
    fn close(&mut self) { self.stream = None; self.wide = None; self.c.sh.idle.store(true, Release); }
    fn start(&mut self) { self.start_with(12); }
    fn start_with(&mut self, ms: u32) {
        for _ in 0..64 { if self.c.sh.ring.buffered() > 16384 || !self.fill() { break; } }
        self.paused_at = None;
        *self.c.state.lock() = PlayState::Playing;
        self.c.sh.fade_ms.store(ms, Relaxed);
        self.c.sh.idle.store(false, Release);
        self.c.sh.playing.store(true, Release);
    }

    fn deck(&self, spec: TrackSpec) -> Result<Deck, String> {
        let src = source::open_as(&spec.path, self.cfg.dop && self.cfg.mode == OutputMode::Exclusive && !self.cfg.space.headphones && self.cfg.space.upmix == 0, true)?;
        let g = &spec.gain;
        let (gain, peak) = match self.cfg.normalization {
            Normalization::Off => (None, None),
            Normalization::Track => (g.track_gain, g.track_peak),
            Normalization::Album => (g.album_gain.or(g.track_gain), g.album_peak.or(g.track_peak)),
        };
        // Never push a peak past full scale.
        let gain_db = if src.info().dop { 0.0 } else { gain.map(|x| (x + self.cfg.gain_offset).min(-gain_to_db(peak.unwrap_or(1.0)))).unwrap_or(0.0) };
        Ok(Deck { spec, src, rs: None, gain: db_to_gain(gain_db), gain_db, done: false })
    }
    /// Make sure a stream is open that suits `rate`; false if the current one has to be replaced.
    fn fits(&self, rate: u32, dop: bool, w: usize) -> bool {
        let Some(s) = &self.stream else { return false };
        s.alive() && w == self.wide.as_ref().map(|w| w.ch).unwrap_or(2) && dop == self.c.sh.dop.load(Relaxed) && (self.cfg.mode == OutputMode::Shared || s.info().rate == rate || self.want == rate)
    }
    /// Channels to open the device with for a source of `from` channels.
    fn width(&self, from: usize) -> usize {
        let id = self.cfg.device.clone().or(self.default_id.clone());
        let dev = self.c.devices.lock().iter().find(|d| Some(&d.id) == id.as_ref()).map(|d| d.channels as usize).unwrap_or(2);
        room::width(from, dev, &self.cfg.space)
    }
    fn ensure_output(&mut self, info: &SourceInfo, w: usize) -> Result<(), String> {
        if self.fits(info.rate, info.dop, w) { return Ok(()); }
        self.close();
        self.c.sh.dop.store(info.dop, Relaxed);
        let req = Request { device: self.cfg.device.clone(), rate: info.rate, mode: self.cfg.mode };
        self.wide = (w > 2).then(|| Arc::new(Wide::new(w, 1 << 19)));
        let make = |wide: &Option<Arc<Wide>>| Renderer::with_wide(self.c.sh.clone(), wide.clone(), info.rate, 24);
        let r = make(&self.wide);
        let s = match self.backend.open(&req, r) {
            Ok(s) => s,
            Err(e) if self.cfg.device.is_some() => {
                self.emit(Event::OutputLost(format!("{e}. Using the default output.")));
                self.cfg.device = None;
                self.wide = None;
                self.backend.open(&Request { device: None, ..req }, Renderer::new(self.c.sh.clone(), info.rate, 24))?
            }
            Err(e) => return Err(e),
        };
        if info.dop && s.info().rate != info.rate { self.c.sh.dop.store(false, Relaxed); return Err(format!("The device cannot carry DSD over PCM at {}", signal::khz(info.rate))); }
        self.want = info.rate;
        *self.c.out.lock() = Some(s.info().clone());
        self.stream = Some(s);
        Ok(())
    }
    fn out_rate(&self) -> u32 { self.stream.as_ref().map(|s| s.info().rate).unwrap_or(44100) }

    fn load(&mut self, spec: TrackSpec, at: f64, play: bool) {
        self.fade_out(12);
        self.flush();
        self.cur = None;
        let r = self.deck(spec.clone()).map_err(|e| (false, e)).and_then(|mut d| {
            let w = self.width(d.src.width());
            self.ensure_output(d.src.info(), w).map_err(|e| (true, e))?;
            self.room = None;
            self.attach(&mut d);
            if at > 0.0 { let rate = d.src.info().rate as f64; d.src.seek((at * rate) as u64).map_err(|e| (false, e))?; }
            Ok(d)
        });
        match r {
            Ok(d) => {
                self.spec = Some(spec);
                self.cur = Some(d);
                self.mark_start(at);
                if play { self.start(); } else { *self.c.state.lock() = PlayState::Paused; self.paused_at = Some(Instant::now()); self.fill(); }
            }
            Err((output, error)) => {
                *self.c.state.lock() = PlayState::Stopped;
                self.emit(if output { Event::OutputError(error) } else { Event::Failed { token: spec.token, error } });
            }
        }
    }
    fn attach(&mut self, d: &mut Deck) {
        let (from, to, w) = (d.src.info().rate, self.out_rate(), d.src.width());
        d.rs = (from != to).then(|| Rs::new(from, to, w));
        let out = self.wide.as_ref().map(|w| w.ch).unwrap_or(2);
        // The room outlives a track change, so its echoes carry across a gapless join.
        if self.room.as_ref().is_some_and(|r| r.matches(w, out, to, &self.cfg.space)) { return; }
        self.drain_room();
        let r = Room::new(w, out, to, &self.cfg.space);
        if let Some(n) = &r.note { self.emit(Event::OutputError(n.clone())); }
        self.room = Some(r);
    }
    fn says(&self) -> Vec<String> { self.room.as_ref().map(|r| r.says.clone()).unwrap_or_default() }
    fn drain_room(&mut self) {
        let Some(r) = &mut self.room else { return };
        self.chunk.clear();
        r.flush(&mut self.chunk);
        if !self.chunk.is_empty() { let free = self.c.sh.ring.free() as usize * 2; self.c.sh.ring.write(&self.chunk[..self.chunk.len().min(free)]); }
    }
    /// After a flush: the current deck starts at `offset` seconds, at the ring's write head.
    fn reset_room(&mut self) { if let (Some(r), Some(d)) = (&self.room, &self.cur) { self.room = Some(Room::new(d.src.width(), r.out, self.out_rate(), &self.cfg.space)); } }
    fn mark_start(&self, offset: f64) {
        self.c.sh.ring.skip_to_end();
        let mut m = self.c.markers.lock();
        m.clear();
        if let Some(d) = &self.cur { m.push_back(Marker { start: self.c.sh.ring.written(), token: d.spec.token, offset, info: d.src.info().clone(), gain_db: d.gain_db, room: self.says(), announced: false }); }
    }

    fn requeue(&mut self, t: Option<TrackSpec>) {
        // If the old "next" is already in the ring but not yet audible, take it back.
        let pending = { let m = self.c.markers.lock(); let r = self.c.sh.ring.read_pos(); m.back().filter(|x| m.len() > 1 && x.start > r).map(|x| (x.token, x.start)) };
        if let Some((tok, start)) = pending {
            if t.as_ref().is_some_and(|t| t.token == tok) { self.next = None; return; }
            if self.c.sh.ring.truncate(start, self.out_rate() as u64 / 5) {
                self.c.markers.lock().pop_back();
                self.cur = None;
            }
        }
        if self.cur.as_ref().is_some_and(|d| Some(d.spec.token) == t.as_ref().map(|t| t.token)) { return; }
        self.next = t;
    }

    /// Decode one step. Returns true if there is more to do right away.
    fn fill(&mut self) -> bool {
        if self.stream.is_none() { return false; }
        if self.cur.as_ref().map_or(true, |d| d.done) { return self.advance(); }
        // Largest block: a FLAC frame at 65535, or one 1536 k-sample resample step.
        if self.c.sh.ring.free() < 140_000 { return false; }
        let d = self.cur.as_mut().unwrap();
        self.chunk.clear();
        let more = d.src.next(&mut self.chunk);
        if d.gain != 1.0 { for s in &mut self.chunk { *s = (*s as f64 * d.gain) as f32; } }
        let ended = !matches!(more, Ok(true));
        if let Some(r) = &mut d.rs {
            let mut out = Vec::with_capacity(self.chunk.len() * 3);
            r.run(&self.chunk, &mut out, ended);
            self.chunk = out;
        }
        self.wchunk.clear();
        if let Some(r) = self.room.as_mut().filter(|r| !r.idle()) {
            let mut out = Vec::with_capacity(self.chunk.len());
            r.process(&self.chunk, &mut out, &mut self.wchunk);
            self.chunk = out;
        }
        if let Some(w) = &self.wide { w.write(self.c.sh.ring.written(), &self.wchunk); }
        let free = self.c.sh.ring.free() as usize * 2;
        self.c.sh.ring.write(&self.chunk[..self.chunk.len().min(free)]);
        d.done = ended;
        self.c.sh.tail.store(ended, Relaxed);
        if let Err(error) = more { let token = d.spec.token; self.emit(Event::Failed { token, error }); }
        true
    }

    /// The current deck is finished: splice in the next one, or wait for the ring to drain.
    fn advance(&mut self) -> bool {
        if let Some(spec) = self.next.clone() {
            match self.deck(spec.clone()) {
                Ok(mut d) => {
                    if self.fits(d.src.info().rate, d.src.info().dop, self.width(d.src.width())) {
                        // Sample-accurate join: the next track's first frame follows the last one's directly.
                        self.attach(&mut d);
                        self.c.markers.lock().push_back(Marker { start: self.c.sh.ring.written() + self.room.as_ref().map(|r| r.pending()).unwrap_or(0), token: spec.token, offset: 0.0, info: d.src.info().clone(), gain_db: d.gain_db, room: self.says(), announced: false });
                        self.next = None;
                        self.cur = Some(d);
                        return true;
                    }
                    self.drain_room();
                    if self.drained() { self.next = None; self.load(spec, 0.0, true); return true; }
                    return false;
                }
                Err(error) => { self.next = None; self.emit(Event::Failed { token: spec.token, error }); return true; }
            }
        }
        self.drain_room();
        if self.state() == PlayState::Playing && self.drained() {
            self.announce();
            self.fade_out(12);
            *self.c.state.lock() = PlayState::Stopped;
            self.paused_at = Some(Instant::now());
            self.emit(Event::Finished);
        }
        false
    }
    fn drained(&self) -> bool {
        let (_, f) = self.c.audible();
        self.c.sh.ring.buffered() == 0 && f >= self.c.sh.ring.read_pos()
    }

    fn announce(&mut self) {
        let (_, f) = self.c.audible();
        let mut started = None;
        {
            let mut m = self.c.markers.lock();
            while m.len() > 1 && m[1].start <= f { m.pop_front(); }
            if self.state() != PlayState::Stopped { if let Some(x) = m.front_mut().filter(|x| !x.announced && x.start <= f) { x.announced = true; started = Some(x.token); } }
        }
        if let Some(t) = started {
            if let Some(d) = self.cur.as_ref().filter(|d| d.spec.token == t) { self.spec = Some(d.spec.clone()); }
            self.emit(Event::Started(t));
        }
    }

    fn watch_device(&mut self) {
        if self.polled.elapsed() < Duration::from_millis(900) { return; }
        self.polled = Instant::now();
        // Let the device sleep, and give it back to other apps, once paused for a while.
        if self.stream.is_some() && self.paused_at.is_some_and(|t| t.elapsed() > Duration::from_secs(8)) && self.state() != PlayState::Playing { self.close(); }
        if self.state() != PlayState::Playing { return; }
        let def = self.backend.default_id();
        let moved = self.cfg.device.is_none() && def != self.default_id && def.is_some();
        self.default_id = def;
        let dead = self.stream.as_ref().is_some_and(|s| !s.alive());
        if !moved && !dead { return; }
        *self.c.devices.lock() = self.backend.devices();
        let (at, spec) = (self.position(), self.heard());
        let gone = self.stream.as_ref().is_some_and(|s| { let id = &s.info().device_id; !self.c.devices.lock().iter().any(|d| &d.id == id) });
        self.fade_out(12);
        self.close();
        // Headphones pulled out: stay quiet rather than blast the speakers.
        if let Some(s) = spec { self.load(s, at, !gone); }
        if gone { self.emit(Event::OutputLost("Output disconnected. Playback paused.".into())); }
    }
}
