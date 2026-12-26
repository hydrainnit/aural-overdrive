//! Speakers in a room, heard through a head. Written for AO from the published structural model
//! (Brown and Duda, 1998): a rigid sphere for the head and a few short echoes for the outer ear.
//! Measured head responses can replace the model.
use realfft::{num_complex::Complex, ComplexToReal, RealFftPlanner, RealToComplex};
use std::{f64::consts::PI, sync::Arc};

/// A virtual speaker. Azimuth in degrees, clockwise from straight ahead; elevation up; distance in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speaker { pub az: f32, pub el: f32, pub dist: f32 }
pub const MAX_SPEAKERS: usize = 12;
pub const FIVE_ONE_TWO: usize = 52;

/// Speaker names and usual places for a channel count, in WAVE order.
pub fn layout(ch: usize) -> Vec<(&'static str, Speaker)> {
    let s = |az: f32, el: f32| Speaker { az, el, dist: 2.0 };
    let (fl, fr, c, lfe) = (("FL", s(-30.0, 0.0)), ("FR", s(30.0, 0.0)), ("C", s(0.0, 0.0)), ("LFE", s(0.0, 0.0)));
    match ch {
        1 => vec![c],
        2 => vec![fl, fr],
        3 => vec![fl, fr, c],
        4 => vec![fl, fr, ("SL", s(-110.0, 0.0)), ("SR", s(110.0, 0.0))],
        5 => vec![fl, fr, c, ("SL", s(-110.0, 0.0)), ("SR", s(110.0, 0.0))],
        6 => vec![fl, fr, c, lfe, ("SL", s(-110.0, 0.0)), ("SR", s(110.0, 0.0))],
        7 => vec![fl, fr, c, lfe, ("BC", s(180.0, 0.0)), ("SL", s(-90.0, 0.0)), ("SR", s(90.0, 0.0))],
        8 => vec![fl, fr, c, lfe, ("BL", s(-140.0, 0.0)), ("BR", s(140.0, 0.0)), ("SL", s(-90.0, 0.0)), ("SR", s(90.0, 0.0))],
        // 5.1.2 has as many channels as 7.1, so it goes by a number of its own.
        FIVE_ONE_TWO => { let mut v = layout(6); v.extend([("TL", s(-80.0, 45.0)), ("TR", s(80.0, 45.0))]); v }
        10 => { let mut v = layout(8); v.extend([("TL", s(-80.0, 45.0)), ("TR", s(80.0, 45.0))]); v }
        _ => { let mut v = layout(8); v.extend([("TFL", s(-45.0, 45.0)), ("TFR", s(45.0, 45.0)), ("TBL", s(-135.0, 45.0)), ("TBR", s(135.0, 45.0))]); v }
    }
}
pub fn layout_name(ch: usize) -> &'static str { match ch { 1 => "Mono", 2 => "Stereo", 3 => "3.0", 4 => "Quad", 5 => "5.0", 6 => "5.1", 7 => "6.1", 8 => "7.1", FIVE_ONE_TWO => "5.1.2", 10 => "7.1.2", 12 => "7.1.4", _ => "Multichannel" } }

fn taps(rate: f64, secs: f64) -> usize { ((rate * secs) as usize).next_power_of_two() }
/// Add a band-limited impulse at a fractional position.
fn pulse(h: &mut [f64], at: f64, g: f64) {
    let c = at.floor() as isize;
    for i in c - 15..=c + 16 { if i >= 0 && (i as usize) < h.len() { let x = i as f64 - at; h[i as usize] += g * crate::sinc(x) * (0.5 + 0.5 * (PI * x / 16.5).cos()); } }
}
/// Head response for one direction: (left, right). `head` is the head radius in metres.
pub fn model(az: f64, el: f64, rate: f64, head: f64) -> (Vec<f64>, Vec<f64>) {
    let (a, e) = (az.to_radians(), el.to_radians());
    let dir = [e.cos() * a.sin(), e.cos() * a.cos(), e.sin()];
    let ear = |side: f64| {
        // Ears sit slightly behind the middle of the head.
        let back = 100f64.to_radians();
        let cos = (dir[0] * side * back.sin() + dir[1] * back.cos()).clamp(-1.0, 1.0);
        let th = cos.acos();
        let c = 343.0;
        let late = if th < PI / 2.0 { -head / c * th.cos() } else { head / c * (th - PI / 2.0) } + head / c;
        let mut h = vec![0f64; taps(rate, 0.0045)];
        let base = late * rate + 16.0;
        pulse(&mut h, base, 1.0);
        // Outer-ear echoes move with elevation; that is what lifts a sound off the horizon.
        let azs = a.abs().min(PI);
        for (r, aa, b, d) in [(0.5, 1.0, 2.0, 1.0), (-1.0, 5.0, 4.0, 0.5), (0.5, 5.0, 7.0, 0.5), (-0.25, 5.0, 11.0, 0.5), (0.25, 5.0, 13.0, 0.5)] {
            let t = (aa * (azs / 2.0).cos() * (d * (PI / 2.0 - e)).sin() + b) * rate / 44_100.0;
            pulse(&mut h, base + t, r * 0.30);
        }
        // Head shadow: one pole and one zero, bright on the near side and dull on the far one.
        let al = 1.05 + 0.95 * (th / 150f64.to_radians() * PI).cos();
        let w0 = c / head;
        let k = rate / w0;
        let (b0, b1, a0, a1) = (1.0 + al * k, 1.0 - al * k, 1.0 + k, 1.0 - k);
        let (mut x1, mut y1) = (0.0, 0.0);
        for v in h.iter_mut() { let y = (b0 * *v + b1 * x1 - a1 * y1) / a0; x1 = *v; y1 = y; *v = y; }
        h
    };
    (ear(-1.0), ear(1.0))
}

pub type HeadFn<'a> = &'a dyn Fn(f64, f64) -> (Vec<f64>, Vec<f64>);

/// N channels in, two ears out, by overlap-add convolution. One frame out for every frame in.
pub struct Binaural { ch: usize, n: usize, fwd: Arc<dyn RealToComplex<f32>>, inv: Arc<dyn ComplexToReal<f32>>, h: Vec<[Vec<Complex<f32>>; 2]>, buf: Vec<Vec<f32>>, tail: [Vec<f32>; 2], fill: usize }
impl Binaural {
    /// `lfe` is the index of a low-frequency channel, if there is one, with the gain it should get.
    pub fn new(sp: &[Speaker], lfe: Option<(usize, f32)>, rate: u32, room: f32, head: HeadFn) -> Self {
        let r = rate as f64;
        let n = taps(r, 0.040);
        let mut p = RealFftPlanner::<f32>::new();
        let (fwd, inv) = (p.plan_fft_forward(n * 2), p.plan_fft_inverse(n * 2));
        // Loudness is judged against a speaker straight ahead at two metres.
        let (l, _) = head(0.0, 0.0);
        let unit = 1.0 / l.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-9);
        let h = sp.iter().enumerate().map(|(i, s)| {
            let mut ir = [vec![0f64; n], vec![0f64; n]];
            if let Some((_, g)) = lfe.filter(|l| l.0 == i) { ir[0][16] = g as f64; ir[1][16] = g as f64; }
            else {
                let mut add = |az: f64, el: f64, g: f64, at: f64| { let (l, r2) = head(az, el); for (e, x) in ir.iter_mut().zip([l, r2]) { let o = (at * r) as usize; for (j, v) in x.iter().enumerate() { if o + j < e.len() { e[o + j] += v * g * unit; } } } };
                let d = s.dist.clamp(0.5, 8.0) as f64;
                add(s.az as f64, s.el as f64, (2.0 / d).min(2.0).powf(0.8), 0.0);
                if room > 0.0 {
                    // First reflections off the walls, ceiling and floor of a 6 x 7 x 2.7 m room.
                    let (a, e) = ((s.az as f64).to_radians(), (s.el as f64).to_radians());
                    let pos = [d * e.cos() * a.sin(), d * e.cos() * a.cos(), d * e.sin()];
                    for (ax, wall, k) in [(0, 3.0, 0.62), (0, -3.0, 0.62), (1, 3.6, 0.52), (1, -3.4, 0.52), (2, 1.5, 0.45), (2, -1.2, 0.50)] {
                        let mut m = pos; m[ax] = 2.0 * wall - m[ax];
                        let q = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
                        add(m[0].atan2(m[1]).to_degrees(), (m[2] / q).asin().to_degrees(), k * room as f64 * 2.0 / q, (q - d).max(0.0) / 343.0);
                    }
                }
            }
            ir.map(|x| { let mut t: Vec<f32> = x.iter().map(|v| (*v * 0.5 / n as f64) as f32).collect(); t.resize(n * 2, 0.0); let mut o = fwd.make_output_vec(); let _ = fwd.process(&mut t, &mut o); o })
        }).collect::<Vec<_>>();
        Binaural { ch: sp.len(), n, fwd, inv, h, buf: vec![vec![0.0; n]; sp.len()], tail: [vec![0.0; n], vec![0.0; n]], fill: 0 }
    }
    fn block(&mut self, out: &mut Vec<f32>, take: usize) {
        let mut acc = [self.fwd.make_output_vec(), self.fwd.make_output_vec()];
        let mut spec = self.fwd.make_output_vec();
        for (c, h) in self.buf.iter_mut().zip(&self.h) {
            c[self.fill..].fill(0.0);
            let mut t = c.clone(); t.resize(self.n * 2, 0.0);
            let _ = self.fwd.process(&mut t, &mut spec);
            for e in 0..2 { for ((a, s), k) in acc[e].iter_mut().zip(&spec).zip(&h[e]) { *a += s * k; } }
        }
        let mut ears = [vec![0f32; self.n * 2], vec![0f32; self.n * 2]];
        for e in 0..2 {
            let last = acc[e].len() - 1; acc[e][0].im = 0.0; acc[e][last].im = 0.0;
            let _ = self.inv.process(&mut acc[e], &mut ears[e]);
            for i in 0..self.n { ears[e][i] += self.tail[e][i]; }
            self.tail[e].copy_from_slice(&ears[e][self.n..]);
        }
        for i in 0..take { out.push(ears[0][i]); out.push(ears[1][i]); }
        self.fill = 0;
    }
    pub fn process(&mut self, x: &[f32], out: &mut Vec<f32>) {
        for f in x.chunks_exact(self.ch) { for (b, v) in self.buf.iter_mut().zip(f) { b[self.fill] = *v; } self.fill += 1; if self.fill == self.n { self.block(out, self.n); } }
    }
    pub fn pending(&self) -> usize { self.fill }
    pub fn flush(&mut self, out: &mut Vec<f32>) { let k = self.fill; if k > 0 { self.block(out, k); } }
}

/// Stereo spread over 5.1 or 7.1: what both sides share moves to the centre, what they do not share
/// moves behind the listener, a little later and duller, the way a room would send it back.
pub struct Upmix { ch: usize, k: f64, ll: f64, rr: f64, lr: f64, line: Vec<f64>, at: usize, d: [usize; 4], lp: f64, lk: f64, bass: [f64; 2], bk: f64 }
impl Upmix {
    pub fn new(ch: usize, rate: u32) -> Self {
        let r = rate as f64;
        let ms = |m: f64| (r * m / 1000.0) as usize;
        let one = |f: f64| 1.0 - (-2.0 * PI * f / r).exp();
        Upmix { ch: if ch >= 8 { 8 } else { 6 }, k: 1.0 - (-1.0 / (r * 0.030)).exp(), ll: 0.0, rr: 0.0, lr: 0.0, line: vec![0.0; ms(40.0).next_power_of_two()], at: 0, d: [ms(11.0), ms(13.0), ms(21.0), ms(25.0)], lp: 0.0, lk: one(7000.0), bass: [0.0; 2], bk: one(90.0) }
    }
    pub fn channels(&self) -> usize { self.ch }
    pub fn process(&mut self, x: &[f32], out: &mut Vec<f32>) {
        let m = self.line.len() - 1;
        for f in x.chunks_exact(2) {
            let (l, r) = (f[0] as f64, f[1] as f64);
            self.ll += (l * l - self.ll) * self.k; self.rr += (r * r - self.rr) * self.k; self.lr += (l * r - self.lr) * self.k;
            let same = (2.0 * self.lr / (self.ll + self.rr + 1e-9)).clamp(0.0, 1.0);
            let c = (l + r) * 0.5 * same * 0.7;
            self.lp += ((l - r) * 0.5 - self.lp) * self.lk;
            self.line[self.at & m] = self.lp;
            let tap = |d: usize| self.line[self.at.wrapping_sub(d) & m];
            let b = (l + r) * 0.5; self.bass[0] += (b - self.bass[0]) * self.bk; self.bass[1] += (self.bass[0] - self.bass[1]) * self.bk;
            let (sl, sr) = (tap(self.d[0]) * 0.9, -tap(self.d[1]) * 0.9);
            out.extend([(l - c * 0.5) as f32, (r - c * 0.5) as f32, c as f32, (self.bass[1] * 0.4) as f32]);
            if self.ch == 8 { out.extend([(tap(self.d[2]) * 0.7) as f32, (-tap(self.d[3]) * 0.7) as f32]); }
            out.extend([sl as f32, sr as f32]);
            self.at = self.at.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ears(az: f32) -> (f64, f64, usize, usize) {
        let head = |a: f64, e: f64| model(a, e, 48000.0, 0.0875);
        let mut b = Binaural::new(&[Speaker { az, el: 0.0, dist: 2.0 }], None, 48000, 0.0, &head);
        let mut x = vec![0f32; 5000]; x[0] = 1.0;
        let mut o = Vec::new(); b.process(&x, &mut o); b.flush(&mut o);
        assert_eq!(o.len(), x.len() * 2);
        let e = |c: usize| o.iter().skip(c).step_by(2).map(|v| (*v as f64).powi(2)).sum::<f64>();
        let first = |c: usize| { let v: Vec<f32> = o.iter().skip(c).step_by(2).copied().collect(); let m = v.iter().fold(0f32, |m, x| m.max(x.abs())); v.iter().position(|x| x.abs() > m * 0.4).unwrap() };
        (e(0), e(1), first(0), first(1))
    }
    #[test]
    fn near_ear_is_louder_and_earlier() {
        let (l, r, tl, tr) = ears(60.0);
        assert!(r > l * 2.0 && tr < tl, "{l} {r} {tl} {tr}");
        // A real head delays the far ear by roughly half a millisecond here.
        let us = (tl - tr) as f64 / 48.0 * 1000.0; assert!((300.0..750.0).contains(&us), "{us}");
        let (l, r, tl, tr) = ears(0.0); assert!((l - r).abs() < l * 1e-6 && tl == tr);
    }
    #[test]
    fn upmix_sends_mono_forward_and_width_back() {
        let run = |sgn: f32| { let mut u = Upmix::new(6, 48000); let x: Vec<f32> = (0..48000).flat_map(|i| { let s = (i as f32 * 0.05).sin() * 0.5; [s, s * sgn] }).collect(); let mut o = vec![]; u.process(&x, &mut o); (0..6).map(|c| o.iter().skip(48000 + c).step_by(6).map(|v| v * v).sum::<f32>()).collect::<Vec<_>>() };
        let m = run(1.0); assert!(m[2] > 100.0 && m[4] < 1e-3);
        let w = run(-1.0); assert!(w[2] < 1e-3 && w[4] > 100.0);
    }
}
