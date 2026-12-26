//! ITU-R BS.1770 / EBU R128 loudness and true peak, stereo.
use crate::sinc;

#[derive(Clone, Copy, Default)]
struct Biquad { b: [f64; 3], a: [f64; 2], z: [[f64; 2]; 2] }
impl Biquad {
    #[inline]
    fn run(&mut self, x: f64, ch: usize) -> f64 {
        let z = &mut self.z[ch];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}
/// K-weighting for any sample rate.
fn k_weighting(rate: f64) -> [Biquad; 2] {
    let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (std::f64::consts::PI * f0 / rate).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad { b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], ..Default::default() };
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (std::f64::consts::PI * f0 / rate).tan();
    let a0 = 1.0 + k / q + k * k;
    let hp = Biquad { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], ..Default::default() };
    [shelf, hp]
}
fn lufs(ms: f64) -> f64 { -0.691 + 10.0 * ms.max(1e-12).log10() }

pub struct LoudnessMeter { k: [Biquad; 2], hop: usize, n: usize, acc: f64, hops: Vec<f64>, keep_all: bool }
impl LoudnessMeter {
    /// `integrated` keeps every 100 ms block so the gated program loudness can be computed.
    pub fn new(rate: u32, integrated: bool) -> Self {
        LoudnessMeter { k: k_weighting(rate as f64), hop: (rate / 10) as usize, n: 0, acc: 0.0, hops: Vec::new(), keep_all: integrated }
    }
    pub fn push(&mut self, buf: &[f32]) {
        for f in buf.chunks_exact(2) {
            for ch in 0..2 { let s = self.k[0].run(f[ch] as f64, ch); let y = self.k[1].run(s, ch); self.acc += y * y; }
            self.n += 1;
            if self.n == self.hop {
                self.hops.push(self.acc / self.hop as f64);
                self.acc = 0.0; self.n = 0;
                if !self.keep_all && self.hops.len() > 64 { self.hops.drain(..32); }
            }
        }
    }
    fn last(&self, n: usize) -> f64 {
        let t = &self.hops[self.hops.len().saturating_sub(n)..];
        if t.is_empty() { -70.0 } else { lufs(t.iter().sum::<f64>() / t.len() as f64).max(-70.0) }
    }
    pub fn momentary(&self) -> f64 { self.last(4) }
    pub fn short_term(&self) -> f64 { self.last(30) }
    pub fn integrated(&self) -> Option<f64> {
        let blocks: Vec<f64> = self.hops.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).filter(|&m| lufs(m) > -70.0).collect();
        if blocks.is_empty() { return None; }
        let gate = lufs(blocks.iter().sum::<f64>() / blocks.len() as f64) - 10.0;
        let g: Vec<f64> = blocks.into_iter().filter(|&m| lufs(m) > gate).collect();
        (!g.is_empty()).then(|| lufs(g.iter().sum::<f64>() / g.len() as f64))
    }
}

/// 4× oversampled peak.
pub struct TruePeak { fir: [[f32; 12]; 4], z: [[f32; 24]; 2], pos: usize, pub peak: f32 }
impl Default for TruePeak { fn default() -> Self { Self::new() } }
impl TruePeak {
    pub fn new() -> Self {
        let mut fir = [[0f32; 12]; 4];
        for (p, row) in fir.iter_mut().enumerate() {
            let mut sum = 0.0;
            for (t, c) in row.iter_mut().enumerate() {
                let x = t as f64 - 5.0 - p as f64 / 4.0;
                let w = 0.5 + 0.5 * (std::f64::consts::PI * x / 6.5).cos();
                *c = (sinc(x) * w) as f32; sum += *c;
            }
            row.iter_mut().for_each(|c| *c /= sum);
        }
        TruePeak { fir, z: [[0.0; 24]; 2], pos: 0, peak: 0.0 }
    }
    pub fn push(&mut self, buf: &[f32]) {
        for f in buf.chunks_exact(2) {
            for ch in 0..2 { self.z[ch][self.pos] = f[ch]; self.z[ch][self.pos + 12] = f[ch]; }
            self.pos = (self.pos + 1) % 12;
            // Inter-sample peaks can't exceed the sample peak by much: skip quiet neighbourhoods.
            if f[0].abs().max(f[1].abs()) * 1.6 < self.peak { continue; }
            for ch in 0..2 {
                let w = &self.z[ch][self.pos..self.pos + 12];
                for row in &self.fir { self.peak = self.peak.max(row.iter().zip(w).map(|(a, b)| a * b).sum::<f32>().abs()); }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_tone_reads_minus_23() {
        // EBU Tech 3341 case 1: stereo 1 kHz sine at -23 dBFS reads -23 LUFS.
        for rate in [44100u32, 48000, 96000] {
            let mut m = LoudnessMeter::new(rate, true);
            let a = 10f64.powf(-23.0 / 20.0);
            let b: Vec<f32> = (0..rate * 5).flat_map(|i| { let s = (a * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / rate as f64).sin()) as f32; [s, s] }).collect();
            m.push(&b);
            let l = m.integrated().unwrap();
            assert!((l + 23.0).abs() < 0.1, "{rate}: {l}");
        }
    }
    #[test]
    fn finds_inter_sample_peak() {
        // fs/4 sine sampled at 45° never shows its true peak in the samples.
        let mut t = TruePeak::new();
        let b: Vec<f32> = (0..4800).flat_map(|i| { let s = (std::f32::consts::FRAC_PI_2 * i as f32 + std::f32::consts::FRAC_PI_4).sin() * 0.5; [s, s] }).collect();
        t.push(&b);
        assert!((t.peak - 0.5).abs() < 0.02, "{}", t.peak);
    }
}
