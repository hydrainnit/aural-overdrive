//! One decode pass per track: waveform, loudness, true peak, and how high the content really reaches.
use crate::{hash, store::cache_dir};
use ao_dsp::{loudness::{LoudnessMeter, TruePeak}, spectrum::Spectrum};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const BUCKETS: usize = 480;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Analysis {
    /// Per bucket: peak 0..255, and brightness (share of energy above ~2 kHz) 0..255.
    pub wave: Vec<(u8, u8)>,
    pub lufs: Option<f64>, pub peak: f64,
    /// Highest frequency with content clearly above the file's own noise floor.
    pub bandwidth_hz: u32,
}
impl Analysis {
    /// ReplayGain 2 reference: -18 LUFS.
    pub fn gain_db(&self) -> Option<f64> { self.lufs.map(|l| -18.0 - l) }
}

fn file(path: &Path, size: u64) -> std::path::PathBuf { let d = cache_dir().join("analysis"); let _ = std::fs::create_dir_all(&d); d.join(format!("{:016x}.json", hash(&format!("2|{size}|{}", path.display())))) }
/// Keep an analysis when only the tags of a file changed.
pub fn carry(path: &Path, from: u64, to: u64) { let _ = std::fs::rename(file(path, from), file(path, to)); }
pub fn cached(path: &Path, size: u64) -> Option<Analysis> { serde_json::from_slice(&std::fs::read(file(path, size)).ok()?).ok() }

pub fn analyze(path: &Path, size: u64, keep_going: impl Fn() -> bool) -> Option<Analysis> {
    if let Some(a) = cached(path, size) { return Some(a); }
    let mut s = ao_engine::source::open(path, false).ok()?;
    let info = s.info().clone();
    let (rate, total) = (info.rate, info.frames.max(1));
    let (mut lm, mut tp) = (LoudnessMeter::new(rate, true), TruePeak::new());
    let mut wave = vec![(0f32, 0f64, 0f64); BUCKETS];
    let mut fft = Spectrum::new(4096);
    let (mut mags, mut hold, mut mono, mut ffts) = (Vec::new(), vec![0f32; 2049], Vec::with_capacity(4096), 0u64);
    let (mut at, mut lp, mut buf) = (0u64, 0f64, Vec::new());
    let k = 1.0 - (-2.0 * std::f64::consts::PI * 2000.0 / rate as f64).exp();
    // About 400 spectra spread over the track are plenty.
    let every = (total / 400).max(4096);
    let mut next_fft = 0;
    while { buf.clear(); s.next(&mut buf).unwrap_or(false) || !buf.is_empty() } {
        if !keep_going() { return None; }
        lm.push(&buf);
        tp.push(&buf);
        for f in buf.chunks_exact(2) {
            let b = &mut wave[((at * BUCKETS as u64 / total) as usize).min(BUCKETS - 1)];
            b.0 = b.0.max(f[0].abs()).max(f[1].abs());
            let m = (f[0] + f[1]) as f64 * 0.5;
            lp += (m - lp) * k;
            b.1 += m * m;
            b.2 += (m - lp) * (m - lp);
            if at >= next_fft { mono.push(m as f32); if mono.len() == 4096 { fft.magnitudes(&mono, &mut mags); for (h, m) in hold.iter_mut().zip(&mags) { *h += m * m; } ffts += 1; mono.clear(); next_fft = at + every; } }
            at += 1;
        }
    }
    let hz = rate as f32 / 4096.0;
    let db: Vec<f32> = hold.iter().map(|e| 10.0 * (e / ffts.max(1) as f32).max(1e-20).log10()).collect();
    // The floor is the quietest stretch in the top half; content must clear it and an absolute limit.
    let floor = db[1024..].chunks(64).map(|c| c.iter().sum::<f32>() / c.len() as f32).fold(f32::MAX, f32::min);
    let limit = (floor + 9.0).max(-125.0);
    let bandwidth_hz = db.windows(8).rposition(|w| w.iter().sum::<f32>() / 8.0 > limit).map(|i| (i as f32 + 4.0) * hz).unwrap_or(0.0) as u32;
    let a = Analysis { wave: wave.iter().map(|w| ((w.0.min(1.0) * 255.0) as u8, ((w.2 / w.1.max(1e-12)).sqrt().min(1.0) * 255.0) as u8)).collect(), lufs: lm.integrated(), peak: tp.peak as f64, bandwidth_hz };
    if let Ok(j) = serde_json::to_vec(&a) { let _ = std::fs::write(file(path, size), j); }
    Some(a)
}
