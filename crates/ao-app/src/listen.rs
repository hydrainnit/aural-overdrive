//! Turns what is being heard right now into what the interface shows: spectrum, history, meters, energy.
use crate::gfx::{Gfx, HIST_ROWS};
use ao_dsp::{loudness::LoudnessMeter, spectrum::{log_bins, Spectrum}};
use ao_engine::{Engine, PlayState};

pub const WAVE: usize = 1024;
pub struct Listen {
    long: Spectrum, short: Spectrum, buf: Vec<f32>, mono: Vec<f32>, m0: Vec<f32>, m1: Vec<f32>,
    pub spec: [f32; 256], pub peak: [f32; 256], hold: [f32; 256],
    /// Interleaved stereo, newest last.
    pub wave: Vec<f32>, pub trace: Vec<f32>,
    pub bass: f32, pub mid: f32, pub high: f32, pub kick: f32, pub level: f32, avg: f32,
    /// Which part of the music moves the interface, how strongly, and the plain numbers behind it.
    pub focus: u8, pub sens: f32, pub drive: f32, beat: f32,
    row: u32, row_t: f32, pub vu: [f32; 2], pub pk: [f32; 2], pub corr: f32,
    lufs: Option<(u32, LoudnessMeter)>, last: u64, pub momentary: f32, pub short_term: f32, pub quiet: bool,
}
fn ease(x: &mut f32, to: f32, dt: f32, up: f32, down: f32) { let k = if to > *x { up } else { down }; *x += (to - *x) * (1.0 - (-dt * k).exp()); }

impl Listen {
    pub fn new() -> Self {
        Listen { long: Spectrum::new(8192), short: Spectrum::new(2048), buf: vec![0.0; 16384 * 2], mono: vec![0.0; 16384], m0: vec![], m1: vec![], spec: [0.0; 256], peak: [0.0; 256], hold: [0.0; 256], wave: vec![0.0; 4096 * 2], trace: vec![0.0; WAVE * 2],
            bass: 0.0, mid: 0.0, high: 0.0, kick: 0.0, level: 0.0, avg: 0.0, focus: 0, sens: 1.0, drive: 0.0, beat: 0.0, row: 0, row_t: 0.0, vu: [-60.0; 2], pk: [-60.0; 2], corr: 0.0, lufs: None, last: 0, momentary: -70.0, short_term: -70.0, quiet: true }
    }
    pub fn head(&self) -> f32 { (self.row as f32 - 0.5) / HIST_ROWS as f32 }

    pub fn update(&mut self, e: &Engine, g: &Gfx, dt: f32) {
        let now = e.now();
        let on = now.state == PlayState::Playing;
        if on { e.scope(&mut self.buf); } else { self.buf.fill(0.0); }
        let rate = now.rate.max(8000);
        // Above 48 k, decimate by averaging so every rate gets the same time window.
        let dec = (rate as usize / 44_100).clamp(1, 4);
        let (n, r) = (16384 / dec, rate as f32 / dec as f32);
        for i in 0..n { let mut s = 0.0; for j in 0..dec { let k = (i * dec + j) * 2; s += self.buf[k] + self.buf[k + 1]; } self.mono[i] = s * 0.5 / dec as f32; }
        let mut target = [0f32; 256];
        if n >= 8192 || dec > 1 {
            let ln = if n >= 8192 { 8192 } else { n };
            if self.long.size != ln { self.long = Spectrum::new(ln); }
            self.long.magnitudes(&self.mono[n - ln..n], &mut self.m0);
            self.short.magnitudes(&self.mono[n - 2048..n], &mut self.m1);
            let (mut a, mut b) = ([0f32; 256], [0f32; 256]);
            let top = 20_000f32.min(r * 0.48);
            log_bins(&self.m0, r, 28.0, top, 3.2, &mut a);
            log_bins(&self.m1, r, 28.0, top, 3.2, &mut b);
            for i in 0..256 {
                // Long window for bass resolution, short one for treble speed.
                let t = ((i as f32 / 256.0 - 0.36) / 0.22).clamp(0.0, 1.0);
                target[i] = ((a[i] * (1.0 - t) + b[i] * t + 66.0) / 62.0).clamp(0.0, 1.0);
            }
        }
        for i in 0..256 {
            let l = (target[i.max(1) - 1] + 2.0 * target[i] + target[(i + 1).min(255)]) * 0.25;
            ease(&mut self.spec[i], l, dt, 38.0, 9.0);
            if self.spec[i] >= self.peak[i] { self.peak[i] = self.spec[i]; self.hold[i] = 0.45; }
            else if self.hold[i] > 0.0 { self.hold[i] -= dt; } else { self.peak[i] = (self.peak[i] - dt * 0.42).max(0.0); }
        }
        let band = |a: usize, b: usize| self.spec[a..b].iter().sum::<f32>() / (b - a) as f32;
        let (b, m, h) = (band(6, 62), band(80, 170), band(180, 250));
        ease(&mut self.bass, b, dt, 30.0, 7.0); ease(&mut self.mid, m, dt, 25.0, 6.0); ease(&mut self.high, h, dt, 30.0, 9.0);
        // The chosen band: its steady energy, and how far it jumps above its own recent average.
        let (lo, hi, gain) = [(8, 56, 5.0), (80, 170, 8.0), (178, 250, 8.0), (8, 250, 9.0), (96, 158, 7.5)][self.focus.min(4) as usize];
        let raw = target[lo..hi].iter().sum::<f32>() / (hi - lo) as f32;
        ease(&mut self.avg, raw, dt, 2.6, 2.6);
        let hit = ((raw - self.avg) * gain).clamp(0.0, 1.0);
        ease(&mut self.beat, hit, dt, 45.0, 6.5);
        ease(&mut self.drive, raw, dt, 26.0, 7.0);
        self.kick = (self.beat * self.sens).min(1.6);

        let tail = self.buf.len();
        self.wave.copy_from_slice(&self.buf[tail - 8192..]);
        // Trigger on a rising zero crossing so steady tones stand still.
        let win = WAVE;
        let from = 4096 - 2 * win;
        let start = (from..4096 - win).find(|&i| i > 0 && self.wave[(i - 1) * 2] + self.wave[(i - 1) * 2 + 1] < 0.0 && self.wave[i * 2] + self.wave[i * 2 + 1] >= 0.0).unwrap_or(4096 - win);
        self.trace.copy_from_slice(&self.wave[start * 2..(start + win) * 2]);
        let (mut e2, mut p, mut lr) = ([0f32; 2], [0f32; 2], 0f32);
        for f in self.wave.chunks_exact(2) { for c in 0..2 { e2[c] += f[c] * f[c]; p[c] = p[c].max(f[c].abs()); } lr += f[0] * f[1]; }
        for c in 0..2 {
            let db = 10.0 * (e2[c] / 4096.0).max(1e-7).log10() + 3.01;
            ease(&mut self.vu[c], db.max(-60.0), dt, 9.0, 7.0);
            let pd = 20.0 * p[c].max(1e-4).log10();
            self.pk[c] = if pd > self.pk[c] { pd } else { (self.pk[c] - dt * 14.0).max(-60.0) };
        }
        let k = lr / (e2[0] * e2[1]).sqrt().max(1e-6);
        ease(&mut self.corr, k, dt, 6.0, 6.0);
        let lv = ((self.vu[0].max(self.vu[1]) + 40.0) / 40.0).clamp(0.0, 1.0);
        ease(&mut self.level, lv, dt, 12.0, 5.0);

        if self.lufs.as_ref().map_or(true, |l| l.0 != rate) { self.lufs = Some((rate, LoudnessMeter::new(rate, false))); self.last = now.frame; }
        if on && now.frame != self.last {
            let new = now.frame.wrapping_sub(self.last);
            if new <= 16384 { let m = &mut self.lufs.as_mut().unwrap().1; m.push(&self.buf[tail - new as usize * 2..]); self.momentary = m.momentary() as f32; self.short_term = m.short_term() as f32; }
            self.last = now.frame;
        }
        g.data_put(&self.spec, &self.peak);
        self.row_t += dt.min(0.1);
        while self.row_t > 1.0 / 45.0 {
            self.row_t -= 1.0 / 45.0;
            let px: [u8; 256] = std::array::from_fn(|i| (self.spec[i] * 255.0) as u8);
            g.hist_put(self.row, &px);
            self.row = (self.row + 1) % HIST_ROWS;
        }
        self.quiet = !on && self.level < 0.004 && self.spec.iter().all(|x| *x < 0.004) && self.peak.iter().all(|x| *x < 0.004);
    }
}
