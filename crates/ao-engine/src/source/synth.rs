//! Signals AO makes itself: a soft tick for lining up picture and sound, and a noise burst for one speaker.
//! Named by paths that start with "ao:", such as "ao:tick" and "ao:speaker/2/8".
use super::{Source, SourceInfo};
pub struct Synth { info: SourceInfo, w: usize, at: u64, kind: Kind, seed: u32, lp: [f32; 3] }
#[derive(Clone, Copy)]
enum Kind { Tick, Speaker(usize) }
pub const TICK_SECS: f64 = 0.75;
impl Synth {
    pub fn open(p: &str) -> Result<Self, String> {
        let part: Vec<&str> = p.split('/').collect();
        let (kind, w, secs) = match part[..] {
            ["ao:tick"] => (Kind::Tick, 2, TICK_SECS * 80.0),
            ["ao:speaker", i, n] => { let (i, n) = (i.parse().map_err(|_| "bad speaker")?, n.parse::<usize>().map_err(|_| "bad layout")?); (Kind::Speaker(i), n.clamp(2, 12), 1.3) }
            _ => return Err("unknown signal".into()),
        };
        Ok(Synth { info: SourceInfo { codec: "Test signal".into(), rate: 48000, bits: 24, channels: w as u32, frames: (secs * 48000.0) as u64, lossy: false, float: false, dsd_rate: None, dop: false }, w, at: 0, kind, seed: 0x9E37_79B9, lp: [0.0; 3] })
    }
}
impl Source for Synth {
    fn info(&self) -> &SourceInfo { &self.info }
    fn width(&self) -> usize { self.w }
    fn next(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        for _ in 0..2048 {
            if self.at >= self.info.frames { return Ok(false); }
            let t = self.at as f64 / 48000.0;
            match self.kind {
                Kind::Tick => { let u = t % TICK_SECS; let hi = ((t / TICK_SECS) as u64 % 4 == 0) as u8 as f64; let s = ((u * (1100.0 + 500.0 * hi) * std::f64::consts::TAU).sin() * (-u * 70.0).exp() * 0.32) as f32; out.extend([s, s]); }
                Kind::Speaker(i) => {
                    // Pink-ish noise: even across the hearing range, gentle on tweeters.
                    self.seed ^= self.seed << 13; self.seed ^= self.seed >> 17; self.seed ^= self.seed << 5;
                    let w = self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                    self.lp[0] = 0.997 * self.lp[0] + 0.03 * w; self.lp[1] = 0.96 * self.lp[1] + 0.09 * w; self.lp[2] = 0.57 * self.lp[2] + 0.31 * w;
                    let edge = ((t * 20.0).min((1.3 - t) * 14.0)).clamp(0.0, 1.0) as f32;
                    let s = (self.lp[0] + self.lp[1] + self.lp[2] + w * 0.05) * 0.16 * edge;
                    for c in 0..self.w { out.push(if c == i { s } else { 0.0 }); }
                }
            }
            self.at += 1;
        }
        Ok(true)
    }
    fn seek(&mut self, f: u64) -> Result<(), String> { self.at = f.min(self.info.frames); Ok(()) }
}
