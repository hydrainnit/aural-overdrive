//! TPDF dither for word-length reduction after processing.
pub struct Dither { s: u64 }
impl Default for Dither { fn default() -> Self { Dither { s: 0x9E37_79B9_7F4A_7C15 } } }
impl Dither {
    #[inline]
    fn uniform(&mut self) -> f64 {
        self.s ^= self.s << 13; self.s ^= self.s >> 7; self.s ^= self.s << 17;
        (self.s >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
    /// Quantise to `bits`, with triangular noise of ±1 LSB.
    #[inline]
    pub fn apply(&mut self, x: f64, bits: u32) -> f64 {
        let q = (1u64 << (bits - 1)) as f64;
        let n = self.uniform() - self.uniform();
        ((x * q + n).round() / q).clamp(-1.0, 1.0 - 1.0 / q)
    }
}
