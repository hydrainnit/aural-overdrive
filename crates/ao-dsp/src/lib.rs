//! Pure signal processing for Aural Overdrive. No I/O, no threads, no platform code.
//! Everything that alters audio runs in f64.
pub mod crossfeed;
pub mod dither;
pub mod dsd;
pub mod eq;
pub mod loudness;
pub mod resample;
pub mod spatial;
pub mod spectrum;

pub fn db_to_gain(db: f64) -> f64 { 10f64.powf(db / 20.0) }
pub fn gain_to_db(g: f64) -> f64 { 20.0 * g.max(1e-12).log10() }

/// Modified Bessel function of the first kind, order 0 (Kaiser windows).
pub(crate) fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, q) = (1.0, 1.0, x * x / 4.0);
    for k in 1..64 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < sum * 1e-18 { break; }
    }
    sum
}
pub(crate) fn kaiser(i: usize, n: usize, beta: f64) -> f64 {
    let r = 2.0 * i as f64 / (n - 1) as f64 - 1.0;
    bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(beta)
}
pub(crate) fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) }
}
