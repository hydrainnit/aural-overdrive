//! The realtime side. `Renderer::render` runs on the device's callback thread:
//! no allocation, no blocking, no system calls.
use crate::{clock_ns, ring::{Ring, Wide}};
use ao_dsp::{crossfeed::Crossfeed, db_to_gain, dither::Dither, eq::{Band, Coefs, Equalizer, MAX_BANDS}};
use parking_lot::Mutex;
use std::sync::{atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*}, Arc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DspSettings { pub eq_on: bool, pub preamp_db: f64, /** the listener asked for this preamp, so it counts even without bands */ pub user_preamp: bool, pub bands: [Band; MAX_BANDS], pub band_count: usize, pub crossfeed: f64 }
impl Default for DspSettings {
    fn default() -> Self { DspSettings { eq_on: false, preamp_db: 0.0, user_preamp: false, bands: [Band::peak(1000.0, 0.0, 1.0); MAX_BANDS], band_count: 0, crossfeed: 0.0 } }
}
impl DspSettings {
    pub fn eq_active(&self) -> bool { self.eq_on && self.bands[..self.band_count].iter().any(|b| !b.is_neutral()) || self.eq_on && self.preamp_db.abs() > 1e-6 && self.user_preamp }
}

/// State shared by the engine thread, the realtime thread and the UI.
pub struct Shared {
    pub ring: Ring,
    pub playing: AtomicBool,
    /// Set by the renderer once its fade-out has finished and it has stopped consuming.
    pub idle: AtomicBool,
    pub volume: AtomicU32,
    pub dop: AtomicBool,
    /// The decoder has nothing more to write, so running dry is the end and not an underrun.
    pub tail: AtomicBool,
    pub underruns: AtomicU32,
    pub clipped: AtomicU32,
    /// Length of the next fade, in ms.
    pub fade_ms: AtomicU32,
    /// Extra delay between AO and the ears that the system does not report, in ms (may be negative).
    pub lag_ms: std::sync::atomic::AtomicI32,
    dsp: Mutex<DspSettings>,
    dsp_gen: AtomicU32,
    seq: AtomicU32,
    cb_frame: AtomicU64,
    cb_ns: AtomicU64,
}
impl Shared {
    pub fn new() -> Self {
        Shared { ring: Ring::new(1 << 19), playing: false.into(), idle: true.into(), volume: 1f32.to_bits().into(), dop: false.into(), tail: false.into(), underruns: 0.into(),
            clipped: 0.into(), fade_ms: 12.into(), lag_ms: 0.into(), dsp: Mutex::new(DspSettings::default()), dsp_gen: 1.into(), seq: 0.into(), cb_frame: 0.into(), cb_ns: 0.into() }
    }
    pub fn set_dsp(&self, d: DspSettings) { *self.dsp.lock() = d; self.dsp_gen.fetch_add(1, Release); }
    pub fn dsp(&self) -> DspSettings { *self.dsp.lock() }
    pub fn volume(&self) -> f32 { f32::from_bits(self.volume.load(Relaxed)) }
    /// (first frame of the last callback, when that callback ran)
    pub fn callback_mark(&self) -> (u64, u64) {
        loop {
            let a = self.seq.load(Acquire);
            let v = (self.cb_frame.load(Acquire), self.cb_ns.load(Acquire));
            if a & 1 == 0 && self.seq.load(Acquire) == a { return v; }
            std::hint::spin_loop();
        }
    }
    fn mark(&self, frame: u64) {
        self.seq.fetch_add(1, AcqRel);
        self.cb_frame.store(frame, Release);
        self.cb_ns.store(clock_ns(), Release);
        self.seq.fetch_add(1, AcqRel);
    }
}
impl Default for Shared { fn default() -> Self { Self::new() } }

const SCRATCH: usize = 4096;
const PAIRS: usize = 6;

pub struct Renderer {
    sh: Arc<Shared>,
    wide: Option<Arc<Wide>>,
    ch: usize,
    rate: f64,
    out_bits: u32,
    fade: f64,
    vol: f64,
    gen: u32,
    set: DspSettings,
    eq: Vec<Equalizer>,
    eq_engaged: bool,
    pre: f64,
    xf: Crossfeed,
    xf_engaged: bool,
    dither: Dither,
    scratch: Box<[f64]>,
    pair: Box<[f64]>,
    dop_phase: bool,
}

impl Renderer {
    pub fn new(sh: Arc<Shared>, rate: u32, out_bits: u32) -> Self { Self::with_wide(sh, None, rate, out_bits) }
    pub fn with_wide(sh: Arc<Shared>, wide: Option<Arc<Wide>>, rate: u32, out_bits: u32) -> Self {
        let vol = sh.volume() as f64;
        let ch = wide.as_ref().map(|w| w.ch).unwrap_or(2);
        Renderer { sh, wide, ch, rate: rate as f64, out_bits, fade: 0.0, vol, gen: 0, set: DspSettings::default(), eq: (0..ch.div_ceil(2).min(PAIRS)).map(|_| Equalizer::new()).collect(),
            eq_engaged: false, pre: 1.0, xf: Crossfeed::new(rate as f64), xf_engaged: false, dither: Dither::default(), scratch: vec![0.0; SCRATCH * ch].into(), pair: vec![0.0; if ch > 2 { SCRATCH * 2 } else { 0 }].into(), dop_phase: false }
    }
    /// Interleaved channels `render` fills.
    pub fn channels(&self) -> usize { self.ch }
    /// Backends learn the real device format only after negotiating it.
    pub fn configure(&mut self, rate: u32, out_bits: u32) { *self = Renderer::with_wide(self.sh.clone(), self.wide.clone(), rate, out_bits); }

    fn refresh(&mut self) {
        let g = self.sh.dsp_gen.load(Acquire);
        if g == self.gen { return; }
        let Some(s) = self.sh.dsp.try_lock() else { return };
        self.set = *s;
        drop(s);
        self.gen = g;
        let active = self.set.eq_active();
        let mut t = [Coefs::IDENTITY; MAX_BANDS];
        if active { for (c, b) in t.iter_mut().zip(&self.set.bands[..self.set.band_count]) { *c = Coefs::design(b, self.rate); } }
        for e in &mut self.eq { e.set_target(&t, self.set.band_count); e.set_channels(self.set.bands[..self.set.band_count].iter().map(|b| b.ch)); }
        self.eq_engaged |= active;
        self.xf_engaged |= self.set.crossfeed > 0.0 && self.ch == 2;
    }

    /// Fill interleaved frames of `channels()` samples.
    pub fn render(&mut self, out: &mut [f32]) {
        for chunk in out.chunks_mut(SCRATCH * self.ch) { self.render_chunk(chunk); }
    }

    fn render_chunk(&mut self, out: &mut [f32]) {
        self.refresh();
        let ch = self.ch;
        let playing = self.sh.playing.load(Acquire);
        let dop = self.sh.dop.load(Relaxed);
        self.sh.mark(self.sh.ring.read_pos());
        if !playing && (self.fade <= 0.0 || dop) {
            self.fade = 0.0;
            self.sh.idle.store(true, Release);
            if dop { self.dop_silence(out) } else { out.fill(0.0) }
            return;
        }
        let n = match &self.wide { Some(w) => { let (at, n) = self.sh.ring.claim(out.len() / ch); w.read(at, &mut out[..n * ch]); n } None => self.sh.ring.read(out) };
        if n * ch < out.len() {
            if playing && !self.sh.tail.load(Relaxed) { self.sh.underruns.fetch_add(1, Relaxed); }
            if dop { self.dop_silence(&mut out[n * ch..]) } else { out[n * ch..].fill(0.0) }
        }
        if dop {
            // Marker phase continues from the data so silence never breaks the DoP lock.
            if n > 0 { self.dop_phase = ((out[n * 2 - 2] * 8_388_608.0) as i32 >> 16) as u8 == 0x05; }
            self.fade = 1.0;
            return;
        }
        let vol = self.sh.volume() as f64;
        let unity = vol == 1.0 && self.vol == 1.0;
        let fading = !(playing && self.fade >= 1.0);
        // Nothing engaged: the samples are not touched at all.
        if unity && !fading && !self.eq_engaged && !self.xf_engaged { return; }

        let buf = &mut self.scratch[..out.len()];
        for (d, s) in buf.iter_mut().zip(out.iter()) { *d = *s as f64; }
        let mut shaped = !unity;
        if self.eq_engaged {
            shaped = true;
            let active = self.set.eq_active();
            let t = if active { db_to_gain(self.set.preamp_db) } else { 1.0 };
            for f in buf.chunks_exact_mut(ch) { self.pre += (t - self.pre) * 0.002; for x in f { *x *= self.pre; } }
            if ch == 2 { self.eq[0].process(buf); } else {
                for (k, e) in self.eq.iter_mut().enumerate() {
                    let two = k * 2 + 1 < ch;
                    let p = &mut self.pair[..buf.len() / ch * 2];
                    for (d, f) in p.chunks_exact_mut(2).zip(buf.chunks_exact(ch)) { d[0] = f[k * 2]; d[1] = if two { f[k * 2 + 1] } else { 0.0 }; }
                    e.process(p);
                    for (d, f) in p.chunks_exact(2).zip(buf.chunks_exact_mut(ch)) { f[k * 2] = d[0]; if two { f[k * 2 + 1] = d[1]; } }
                }
            }
            if !active && (self.pre - 1.0).abs() < 1e-7 && self.eq.iter().all(|e| e.settled()) { self.eq_engaged = false; self.pre = 1.0; for e in &mut self.eq { *e = Equalizer::new(); } }
        }
        if self.xf_engaged {
            shaped = true;
            self.xf.process(buf, self.set.crossfeed);
            if self.set.crossfeed <= 0.0 { self.xf_engaged = false; self.xf = Crossfeed::new(self.rate); }
        }
        let k = 1.0 - (-1.0 / (self.rate * 0.008)).exp();
        let step = 1000.0 / (self.rate * self.sh.fade_ms.load(Relaxed).max(4) as f64);
        let dir = if playing { step } else { -step };
        for f in buf.chunks_exact_mut(ch) {
            self.vol += (vol - self.vol) * k;
            if (self.vol - vol).abs() < 1e-6 { self.vol = vol; }
            self.fade = (self.fade + dir).clamp(0.0, 1.0);
            let g = self.vol * self.fade * self.fade * (3.0 - 2.0 * self.fade);
            for x in f { *x *= g; }
        }
        let mut clipped = 0;
        for (d, s) in out.iter_mut().zip(buf.iter()) {
            let mut x = *s;
            if shaped && self.out_bits <= 16 { x = self.dither.apply(x, 16); }
            if x.abs() > 1.0 { clipped += 1; x = x.clamp(-1.0, 1.0); }
            *d = x as f32;
        }
        if clipped > 0 { self.sh.clipped.fetch_add(clipped, Relaxed); }
    }

    fn dop_silence(&mut self, out: &mut [f32]) {
        for f in out.chunks_exact_mut(2) {
            self.dop_phase = !self.dop_phase;
            let s = crate::source::dop_sample(self.dop_phase, 0x69, 0x69);
            f[0] = s; f[1] = s;
        }
    }
}
