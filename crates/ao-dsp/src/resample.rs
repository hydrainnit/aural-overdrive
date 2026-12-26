//! Rational polyphase windowed-sinc sample-rate conversion. Linear phase, f64 kernel, ~140 dB stop band.
use crate::{kaiser, sinc};

fn gcd(a: u32, b: u32) -> u32 { if b == 0 { a } else { gcd(b, a % b) } }

pub struct Resampler { l: usize, m: usize, taps: usize, bank: Vec<f64>, hist: Vec<f64>, phase: usize, primed: bool, pub from: u32, pub to: u32 }

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let g = gcd(from, to);
        let (l, m) = ((to / g) as usize, (from / g) as usize);
        // Transition band sits just under the lower Nyquist.
        let ratio = (to as f64 / from as f64).min(1.0);
        let taps = ((160.0 / ratio).ceil() as usize).next_multiple_of(4).min(1536);
        let n = taps * l;
        let fc = 0.5 * ratio * 0.948;
        let beta = 14.0;
        let mut bank = vec![0.0; n];
        for p in 0..l {
            let mut sum = 0.0;
            for t in 0..taps {
                // Prototype index for phase p, tap t (tap 0 = oldest sample).
                let idx = (taps - 1 - t) * l + p;
                let x = (idx as f64 - (n - 1) as f64 / 2.0) / l as f64;
                let v = 2.0 * fc * sinc(2.0 * fc * x) * kaiser(idx, n, beta);
                bank[p * taps + t] = v;
                sum += v;
            }
            for t in 0..taps { bank[p * taps + t] /= sum; }
        }
        Resampler { l, m, taps, bank, hist: Vec::new(), phase: 0, primed: false, from, to }
    }
    pub fn reset(&mut self) { self.hist.clear(); self.phase = 0; self.primed = false; }

    /// Interleaved stereo in, interleaved stereo appended to `out`. Group delay is removed at the start.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if !self.primed { self.hist = vec![0.0; (self.taps / 2 - 1) * 2]; self.primed = true; }
        self.hist.extend(input.iter().map(|&x| x as f64));
        let frames = self.hist.len() / 2;
        let mut at = 0usize;
        while at + self.taps <= frames {
            let c = &self.bank[self.phase * self.taps..(self.phase + 1) * self.taps];
            let w = &self.hist[at * 2..(at + self.taps) * 2];
            let mut acc = [[0.0f64; 2]; 4];
            for (c4, w8) in c.chunks_exact(4).zip(w.chunks_exact(8)) {
                for i in 0..4 { acc[i][0] += c4[i] * w8[2 * i]; acc[i][1] += c4[i] * w8[2 * i + 1]; }
            }
            out.push(acc.iter().map(|a| a[0]).sum::<f64>() as f32);
            out.push(acc.iter().map(|a| a[1]).sum::<f64>() as f32);
            self.phase += self.m;
            at += self.phase / self.l;
            self.phase %= self.l;
        }
        self.hist.drain(..at.min(frames) * 2);
    }
    /// Push the filter tail out at end of stream.
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        if self.primed { let z = vec![0.0f32; self.taps / 2 * 2]; self.process(&z, out); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;
    /// Residual after removing the best-fit sine, in dB relative to it.
    fn thdn(x: &[f64], f: f64, rate: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        let n = x.len() as f64;
        for (i, v) in x.iter().enumerate() { let p = 2.0 * PI * f * i as f64 / rate; s += v * p.sin(); c += v * p.cos(); }
        let (s, c) = (s * 2.0 / n, c * 2.0 / n);
        let res: f64 = x.iter().enumerate().map(|(i, v)| { let p = 2.0 * PI * f * i as f64 / rate; (v - s * p.sin() - c * p.cos()).powi(2) }).sum();
        10.0 * (res / n / ((s * s + c * c) / 2.0)).log10()
    }
    #[test]
    fn sine_is_clean_both_ways() {
        for (from, to) in [(44100u32, 48000u32), (96000, 44100), (192000, 48000), (44100, 96000)] {
            let mut r = Resampler::new(from, to);
            let inp: Vec<f32> = (0..from).flat_map(|i| { let s = (0.5 * (2.0 * PI * 1000.0 * i as f64 / from as f64).sin()) as f32; [s, s] }).collect();
            let mut out = Vec::new();
            for c in inp.chunks(3002) { r.process(c, &mut out); }
            r.flush(&mut out);
            assert!((out.len() as i64 / 2 - to as i64).abs() <= 2, "{} vs {to}", out.len() / 2);
            let mid: Vec<f64> = out[(to / 5) as usize * 2..(to * 4 / 5) as usize * 2].iter().step_by(2).map(|&x| x as f64).collect();
            let t = thdn(&mid, 1000.0, to as f64);
            println!("{from}->{to}: THD+N {t:.1} dB");
            assert!(t < -130.0, "{from}->{to}: {t}");
        }
    }
    #[test]
    fn rejects_aliases() {
        // 30 kHz in 96 k must vanish at 44.1 k.
        let mut r = Resampler::new(96000, 44100);
        let inp: Vec<f32> = (0..96000).flat_map(|i| { let s = (0.5 * (2.0 * PI * 30000.0 * i as f64 / 96000.0).sin()) as f32; [s, s] }).collect();
        let mut out = Vec::new(); r.process(&inp, &mut out);
        let pk = out[20000..70000].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(20.0 * pk.log10() < -120.0, "{}", 20.0 * pk.log10());
    }
}
