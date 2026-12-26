//! Parametric EQ: RBJ biquads in transposed direct form II, f64, with click-free coefficient smoothing.
use std::f64::consts::PI;

pub const MAX_BANDS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandKind { Peak, LowShelf, HighShelf, LowPass, HighPass, Notch, BandPass }
/// Which part of the stereo picture a band works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ch { #[default] Both, Left, Right, Mid, Side }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band { pub on: bool, pub kind: BandKind, pub freq: f64, pub gain_db: f64, pub q: f64, pub ch: Ch }

impl Band {
    pub fn peak(freq: f64, gain_db: f64, q: f64) -> Self { Band { on: true, kind: BandKind::Peak, freq, gain_db, q, ch: Ch::Both } }
    /// True when the band cannot change the signal.
    pub fn is_neutral(&self) -> bool {
        !self.on || (self.gain_db.abs() < 1e-6 && matches!(self.kind, BandKind::Peak | BandKind::LowShelf | BandKind::HighShelf))
    }
}

/// Normalised coefficients (a0 = 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefs { pub b0: f64, pub b1: f64, pub b2: f64, pub a1: f64, pub a2: f64 }

impl Coefs {
    pub const IDENTITY: Coefs = Coefs { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    pub fn design(b: &Band, rate: f64) -> Coefs {
        if b.is_neutral() { return Self::IDENTITY; }
        let f = b.freq.clamp(5.0, rate * 0.49);
        let w = 2.0 * PI * f / rate;
        let (s, c) = w.sin_cos();
        let q = b.q.clamp(0.05, 40.0);
        let al = s / (2.0 * q);
        let a = 10f64.powf(b.gain_db / 40.0);
        let sq = 2.0 * a.sqrt() * al;
        let (b0, b1, b2, a0, a1, a2) = match b.kind {
            BandKind::Peak => (1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a),
            BandKind::LowShelf => (
                a * ((a + 1.0) - (a - 1.0) * c + sq), 2.0 * a * ((a - 1.0) - (a + 1.0) * c), a * ((a + 1.0) - (a - 1.0) * c - sq),
                (a + 1.0) + (a - 1.0) * c + sq, -2.0 * ((a - 1.0) + (a + 1.0) * c), (a + 1.0) + (a - 1.0) * c - sq),
            BandKind::HighShelf => (
                a * ((a + 1.0) + (a - 1.0) * c + sq), -2.0 * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - sq),
                (a + 1.0) - (a - 1.0) * c + sq, 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - sq),
            BandKind::LowPass => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            BandKind::HighPass => ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            BandKind::Notch => (1.0, -2.0 * c, 1.0, 1.0 + al, -2.0 * c, 1.0 - al),
            BandKind::BandPass => (al, 0.0, -al, 1.0 + al, -2.0 * c, 1.0 - al),
        };
        Coefs { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
    }

    pub fn magnitude(&self, freq: f64, rate: f64) -> f64 {
        let w = 2.0 * PI * freq / rate;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let n = (self.b0 + self.b1 * c1 + self.b2 * c2).hypot(self.b1 * s1 + self.b2 * s2);
        let d = (1.0 + self.a1 * c1 + self.a2 * c2).hypot(self.a1 * s1 + self.a2 * s2);
        n / d
    }

    #[inline]
    fn approach(&mut self, t: &Coefs, k: f64) {
        self.b0 += (t.b0 - self.b0) * k; self.b1 += (t.b1 - self.b1) * k; self.b2 += (t.b2 - self.b2) * k;
        self.a1 += (t.a1 - self.a1) * k; self.a2 += (t.a2 - self.a2) * k;
    }
}

/// Combined response in dB at `freq`.
pub fn response_db(bands: &[Band], freq: f64, rate: f64) -> f64 {
    bands.iter().map(|b| 20.0 * Coefs::design(b, rate).magnitude(freq, rate).max(1e-9).log10()).sum()
}

/// Highest boost anywhere in the audible band: how much headroom the EQ needs.
pub fn peak_boost_db(bands: &[Band], rate: f64) -> f64 {
    let coefs: Vec<Coefs> = bands.iter().map(|b| Coefs::design(b, rate)).collect();
    let top = 20_000f64.min(rate * 0.49);
    let at = |f: f64| -> f64 { coefs.iter().map(|c| 20.0 * c.magnitude(f, rate).max(1e-9).log10()).sum() };
    let sweep = (0..=256).map(|i| at(20.0 * (top / 20.0).powf(i as f64 / 256.0)));
    let centres = bands.iter().filter(|b| b.on).map(|b| at(b.freq.clamp(5.0, top)));
    sweep.chain(centres).fold(0.0, f64::max)
}

#[derive(Clone, Copy)]
struct Section { cur: Coefs, z: [[f64; 2]; 2], ch: Ch }

/// Fixed-size and allocation-free, so it can live on the realtime thread.
pub struct Equalizer { sections: [Section; MAX_BANDS], target: [Coefs; MAX_BANDS], used: usize }

impl Default for Equalizer { fn default() -> Self { Self::new() } }
impl Equalizer {
    pub fn new() -> Self {
        Equalizer { sections: [Section { cur: Coefs::IDENTITY, z: [[0.0; 2]; 2], ch: Ch::Both }; MAX_BANDS], target: [Coefs::IDENTITY; MAX_BANDS], used: 0 }
    }
    pub fn set_target(&mut self, t: &[Coefs; MAX_BANDS], used: usize) { self.target = *t; self.used = self.used.max(used.min(MAX_BANDS)); }
    /// Point each band at both channels, one of them, or the mid or side signal.
    pub fn set_channels(&mut self, c: impl Iterator<Item = Ch>) { for (s, c) in self.sections.iter_mut().zip(c) { if s.ch != c { s.ch = c; s.z = [[0.0; 2]; 2]; } } }
    /// True once smoothing has reached the target.
    pub fn settled(&self) -> bool {
        self.sections[..self.used].iter().zip(&self.target).all(|(s, t)| {
            [(s.cur.b0, t.b0), (s.cur.b1, t.b1), (s.cur.b2, t.b2), (s.cur.a1, t.a1), (s.cur.a2, t.a2)].iter().all(|(a, b)| (a - b).abs() < 1e-7)
        })
    }
    pub fn reset(&mut self) { for s in &mut self.sections { s.z = [[0.0; 2]; 2]; } }

    /// Process interleaved stereo in place.
    pub fn process(&mut self, buf: &mut [f64]) {
        for block in buf.chunks_mut(64) {
            for (s, t) in self.sections[..self.used].iter_mut().zip(&self.target) {
                s.cur.approach(t, 0.08);
                let c = s.cur;
                let ms = matches!(s.ch, Ch::Mid | Ch::Side);
                let lanes = match s.ch { Ch::Both => 0..2, Ch::Left | Ch::Mid => 0..1, Ch::Right | Ch::Side => 1..2 };
                for f in block.chunks_exact_mut(2) {
                    if ms { let (m, d) = ((f[0] + f[1]) * 0.5, (f[0] - f[1]) * 0.5); f[0] = m; f[1] = d; }
                    for ch in lanes.clone() {
                        let x = f[ch];
                        let z = &mut s.z[ch];
                        let y = c.b0 * x + z[0];
                        z[0] = c.b1 * x - c.a1 * y + z[1] + 1e-30;
                        z[1] = c.b2 * x - c.a2 * y;
                        f[ch] = y;
                    }
                    if ms { let (m, d) = (f[0], f[1]); f[0] = m + d; f[1] = m - d; }
                }
            }
        }
    }
}

/// Parse an AutoEQ / Equalizer APO "ParametricEQ.txt". Returns (preamp dB, bands).
pub fn parse_autoeq(text: &str) -> Option<(f64, Vec<Band>)> {
    let (mut pre, mut bands) = (0.0, Vec::new());
    for line in text.lines() {
        let l = line.trim();
        let low = l.to_ascii_lowercase();
        let tok: Vec<&str> = l.split_whitespace().collect();
        let after = |k: &str| tok.iter().position(|t| t.eq_ignore_ascii_case(k)).and_then(|i| tok.get(i + 1)).and_then(|v| v.parse::<f64>().ok());
        if low.starts_with("preamp") {
            pre = tok.iter().find_map(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
        } else if low.starts_with("filter") {
            let has = |k: &str| tok.iter().any(|t| t.eq_ignore_ascii_case(k));
            let kind = if has("PK") || has("PEQ") { BandKind::Peak } else if has("LSC") || has("LS") || has("LSQ") { BandKind::LowShelf }
                else if has("HSC") || has("HS") || has("HSQ") { BandKind::HighShelf } else if has("LP") || has("LPQ") { BandKind::LowPass }
                else if has("HP") || has("HPQ") { BandKind::HighPass } else if has("NO") { BandKind::Notch } else if has("BP") { BandKind::BandPass } else { continue };
            let Some(freq) = after("Fc") else { continue };
            if bands.len() < MAX_BANDS {
                bands.push(Band { on: !has("OFF"), kind, freq, gain_db: after("Gain").unwrap_or(0.0), q: after("Q").unwrap_or(0.7071), ch: Ch::Both });
            }
        }
    }
    (!bands.is_empty()).then_some((pre, bands))
}

/// The same format, for other players and for sharing. Bands limited to one side have no equivalent there.
pub fn export_autoeq(preamp: f64, bands: &[Band]) -> String {
    let mut o = format!("Preamp: {preamp:.1} dB\n");
    for (i, b) in bands.iter().enumerate() {
        let k = match b.kind { BandKind::Peak => "PK", BandKind::LowShelf => "LSC", BandKind::HighShelf => "HSC", BandKind::LowPass => "LPQ", BandKind::HighPass => "HPQ", BandKind::Notch => "NO", BandKind::BandPass => "BP" };
        o += &format!("Filter {}: {} {k} Fc {:.0} Hz Gain {:.1} dB Q {:.3}\n", i + 1, if b.on { "ON" } else { "OFF" }, b.freq, b.gain_db, b.q);
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn side_band_leaves_mono_alone_and_export_round_trips() {
        let mut b = Band::peak(1000.0, 9.0, 1.0); b.ch = Ch::Side;
        let mut t = [Coefs::IDENTITY; MAX_BANDS]; t[0] = Coefs::design(&b, 48000.0);
        let mut eq = Equalizer::new(); eq.set_target(&t, 1); eq.set_channels([Ch::Side].into_iter());
        let src: Vec<f64> = (0..4800).flat_map(|i| { let s = (i as f64 * 0.13).sin() * 0.3; [s, s] }).collect();
        let mut buf = src.clone(); eq.process(&mut buf);
        assert!(src.iter().zip(&buf).all(|(a, b)| (a - b).abs() < 1e-12));
        let (p, r) = parse_autoeq(&export_autoeq(-4.5, &[Band::peak(440.0, 3.5, 1.25)])).unwrap();
        assert_eq!((p, r[0].freq, r[0].gain_db, r[0].q), (-4.5, 440.0, 3.5, 1.25));
    }
    #[test]
    fn peak_hits_gain_at_centre() {
        for kind_gain in [-12.0, -3.0, 6.0, 12.0] {
            let b = Band::peak(1000.0, kind_gain, 1.4);
            assert!((response_db(&[b], 1000.0, 48000.0) - kind_gain).abs() < 1e-9);
        }
    }
    #[test]
    fn measured_gain_matches_response() {
        let bands = [Band::peak(1000.0, 6.0, 1.0), Band { on: true, kind: BandKind::LowShelf, freq: 120.0, gain_db: 4.0, q: 0.7, ch: Ch::Both }];
        let mut t = [Coefs::IDENTITY; MAX_BANDS];
        for (i, b) in bands.iter().enumerate() { t[i] = Coefs::design(b, 48000.0); }
        for f in [60.0, 500.0, 1000.0, 5000.0] {
            let mut eq = Equalizer::new();
            eq.set_target(&t, 2);
            let mut buf: Vec<f64> = (0..96000).flat_map(|i| { let s = (2.0 * PI * f * i as f64 / 48000.0).sin() * 0.25; [s, s] }).collect();
            eq.process(&mut buf);
            let rms = |b: &[f64]| (b.iter().map(|x| x * x).sum::<f64>() / b.len() as f64).sqrt();
            let g = 20.0 * (rms(&buf[96000..]) / (0.25 / 2f64.sqrt())).log10();
            assert!((g - response_db(&bands, f, 48000.0)).abs() < 0.02, "{f}: {g}");
        }
    }
    #[test]
    fn parses_autoeq() {
        let (p, b) = parse_autoeq("Preamp: -6.5 dB\nFilter 1: ON PK Fc 105 Hz Gain -2.3 dB Q 0.70\nFilter 2: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70\n").unwrap();
        assert_eq!(p, -6.5); assert_eq!(b.len(), 2); assert_eq!(b[1].kind, BandKind::LowShelf); assert_eq!(b[0].gain_db, -2.3);
    }
}
