//! Display analysis: log-frequency magnitude bins with meter-style ballistics.
use realfft::{num_complex::Complex, RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub struct Spectrum { fft: Arc<dyn RealToComplex<f32>>, window: Vec<f32>, tmp: Vec<f32>, out: Vec<Complex<f32>>, scratch: Vec<Complex<f32>>, pub size: usize }
impl Spectrum {
    pub fn new(size: usize) -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(size);
        let window: Vec<f32> = (0..size).map(|i| {
            let x = 2.0 * std::f32::consts::PI * i as f32 / size as f32;
            0.35875 - 0.48829 * x.cos() + 0.14128 * (2.0 * x).cos() - 0.01168 * (3.0 * x).cos()
        }).collect();
        Spectrum { tmp: vec![0.0; size], out: fft.make_output_vec(), scratch: fft.make_scratch_vec(), window, fft, size }
    }
    /// Amplitude spectrum (full-scale sine = 1.0) of the mono samples in `x` (len == size).
    pub fn magnitudes(&mut self, x: &[f32], mags: &mut Vec<f32>) {
        for ((t, s), w) in self.tmp.iter_mut().zip(x).zip(&self.window) { *t = s * w; }
        let _ = self.fft.process_with_scratch(&mut self.tmp, &mut self.out, &mut self.scratch);
        let k = 2.0 / (self.size as f32 * 0.35875);
        mags.clear();
        mags.extend(self.out.iter().map(|c| c.norm() * k));
    }
}

/// Fold linear magnitudes into `n` log-spaced bins between `lo` and `hi` Hz, in dB with a gentle tilt.
pub fn log_bins(mags: &[f32], rate: f32, lo: f32, hi: f32, tilt_db_oct: f32, out: &mut [f32]) {
    let hz = rate / (2.0 * (mags.len() - 1) as f32);
    let n = out.len() as f32;
    let last = (mags.len() - 1) as f32;
    for (i, o) in out.iter_mut().enumerate() {
        let f0 = lo * (hi / lo).powf(i as f32 / n);
        let f1 = lo * (hi / lo).powf((i + 1) as f32 / n);
        let (a, b) = (f0 / hz, f1 / hz);
        let m = if a >= last { 0.0 } else if b - a < 1.5 {
            // Fewer than ~1 FFT bin: interpolate so the bass is smooth, not stepped.
            let c = ((a + b) * 0.5).min(last - 1.001).max(0.0);
            let (j, t) = (c as usize, c.fract());
            let t = t * t * (3.0 - 2.0 * t);
            mags[j] * (1.0 - t) + mags[j + 1] * t
        } else {
            mags[a as usize..(b as usize + 1).min(mags.len())].iter().fold(0.0f32, |m, &x| m.max(x))
        };
        let fc = (f0 * f1).sqrt();
        *o = 20.0 * m.max(1e-7).log10() + tilt_db_oct * (fc / 1000.0).log2();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_scale_sine_reads_zero_db() {
        let mut s = Spectrum::new(4096);
        let f = 48000.0 / 4096.0 * 100.0;
        let x: Vec<f32> = (0..4096).map(|i| (2.0 * std::f32::consts::PI * f * i as f32 / 48000.0).sin()).collect();
        let mut m = Vec::new();
        s.magnitudes(&x, &mut m);
        assert!((m[100] - 1.0).abs() < 0.01);
    }
}
