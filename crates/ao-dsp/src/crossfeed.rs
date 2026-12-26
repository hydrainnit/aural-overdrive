//! Headphone crossfeed. Low frequencies of each channel are partly swapped for the other channel's.
//! `out = in - k*LP(in) + k*LP(other)`: mono content passes through exactly unchanged.
pub struct Crossfeed { a: f64, z: [f64; 2], k: f64 }
impl Crossfeed {
    pub fn new(rate: f64) -> Self { Crossfeed { a: 1.0 - (-2.0 * std::f64::consts::PI * 700.0 / rate).exp(), z: [0.0; 2], k: 0.0 } }
    /// `amount` 0..=1.
    pub fn process(&mut self, buf: &mut [f64], amount: f64) {
        let target = amount.clamp(0.0, 1.0) * 0.42;
        for f in buf.chunks_exact_mut(2) {
            self.k += (target - self.k) * 0.0005;
            self.z[0] += (f[0] - self.z[0]) * self.a;
            self.z[1] += (f[1] - self.z[1]) * self.a;
            let d = self.k * (self.z[1] - self.z[0]);
            f[0] += d;
            f[1] -= d;
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn mono_is_untouched() {
        let mut c = super::Crossfeed::new(48000.0);
        let src: Vec<f64> = (0..9600).flat_map(|i| { let s = (i as f64 * 0.05).sin(); [s, s] }).collect();
        let mut b = src.clone();
        c.process(&mut b, 1.0);
        assert_eq!(src, b);
    }
}
