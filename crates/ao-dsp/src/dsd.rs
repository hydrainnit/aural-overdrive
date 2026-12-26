//! DSD to PCM: 64 fs (or 128/256) one-bit streams are low-passed and decimated by a table-driven FIR.
use crate::{kaiser, sinc};

/// One channel of DSD→PCM conversion. Input bytes are MSB-first in time.
pub struct DsdDecimator { tables: Vec<[f64; 256]>, hist: Vec<u8>, pos: usize, step: usize, count: usize }

impl DsdDecimator {
    /// `decimation` = DSD bits per output sample, a multiple of 8.
    pub fn new(decimation: usize) -> Self {
        assert!(decimation % 8 == 0 && decimation > 0);
        let taps = decimation * 48;
        // -6 dB at 0.42 of the output rate and capped at 40 kHz-equivalent: keeps shaped noise out.
        let fc = 0.42 / decimation as f64;
        let mut h: Vec<f64> = (0..taps)
            .map(|i| 2.0 * fc * sinc(2.0 * fc * (i as f64 - (taps - 1) as f64 / 2.0)) * kaiser(i, taps, 13.0)).collect();
        let sum: f64 = h.iter().sum();
        // 0 dBSD is 50 % modulation; +6 dB puts it at PCM full scale.
        h.iter_mut().for_each(|x| *x *= 2.0 / sum);
        let tables = h.chunks(8).map(|c| {
            let mut t = [0.0; 256];
            for (b, v) in t.iter_mut().enumerate() {
                *v = (0..8).map(|i| if b >> (7 - i) & 1 == 1 { c[i] } else { -c[i] }).sum();
            }
            t
        }).collect::<Vec<_>>();
        let n = tables.len();
        DsdDecimator { tables, hist: vec![0x69; n], pos: 0, step: decimation / 8, count: 0 }
    }
    /// Push one byte; returns a sample every `decimation / 8` bytes.
    #[inline]
    pub fn push(&mut self, byte: u8) -> Option<f64> {
        self.hist[self.pos] = byte;
        self.pos = (self.pos + 1) % self.hist.len();
        self.count += 1;
        if self.count < self.step { return None; }
        self.count = 0;
        let (new, old) = self.hist.split_at(self.pos);
        let split = old.len();
        let mut acc = 0.0;
        for (t, &b) in self.tables[..split].iter().zip(old) { acc += t[b as usize]; }
        for (t, &b) in self.tables[split..].iter().zip(new) { acc += t[b as usize]; }
        Some(acc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sigma_delta_sine_round_trips() {
        // Second-order modulator, 1 kHz at half of 0 dBSD (0.25 of the bit range → 0.5 FS PCM).
        let rate = 2_822_400.0;
        let (mut i1, mut i2, mut byte, mut nb) = (0.0f64, 0.0f64, 0u8, 0);
        let mut d = DsdDecimator::new(32);
        let mut out = Vec::new();
        for n in 0..(rate as usize / 4) {
            let x = 0.25 * (2.0 * std::f64::consts::PI * 1000.0 * n as f64 / rate).sin();
            let y = if i2 >= 0.0 { 1.0 } else { -1.0 };
            i1 += x - y; i2 += i1 - y;
            byte = byte << 1 | (y > 0.0) as u8; nb += 1;
            if nb == 8 { if let Some(s) = d.push(byte) { out.push(s) } nb = 0; byte = 0; }
        }
        let tail = &out[out.len() / 2..];
        let peak = tail.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        assert!((peak - 0.5).abs() < 0.02, "{peak}");
    }
}
