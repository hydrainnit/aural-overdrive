//! File decoding. Every source yields interleaved stereo f32 at its native rate.
//! f32 holds 24-bit integers exactly, so lossless files stay lossless.
mod dsf;
mod ffmpeg;
mod sym;
mod synth;
pub use synth::TICK_SECS;
use std::path::{Path, PathBuf};
pub use symphonia::core::io::MediaSource;

/// Audio that lives elsewhere. `whole` waits for the complete file, for decoders that need one.
pub struct Remote { pub src: Box<dyn MediaSource>, pub whole: Box<dyn Fn() -> Result<PathBuf, String>> }
type Opener = Box<dyn Fn(&str) -> Result<Remote, String> + Send + Sync>;
static REMOTE: std::sync::OnceLock<Opener> = std::sync::OnceLock::new();
/// Feed every audio packet of a file to `f` and return the hash: equal hashes mean identical sound.
pub fn packets(p: &std::path::Path, f: &mut dyn FnMut(&mut std::collections::hash_map::DefaultHasher, &[u8])) -> Result<u64, String> { sym::packets(p, f) }
/// Install the opener for `ao:net/…` paths.
pub fn set_remote(f: Opener) { let _ = REMOTE.set(f); }

#[derive(Clone, Debug, PartialEq)]
pub struct SourceInfo {
    pub codec: String, pub rate: u32, pub bits: u32, pub channels: u32, pub frames: u64,
    pub lossy: bool, pub float: bool, pub dsd_rate: Option<u32>, pub dop: bool,
}
impl SourceInfo { pub fn secs(&self) -> f64 { self.frames as f64 / self.rate.max(1) as f64 } }

pub trait Source: Send {
    fn info(&self) -> &SourceInfo;
    /// Interleaved channels that `next` yields: 2 unless opened wide.
    fn width(&self) -> usize { 2 }
    /// Append the next block to `out`. Returns false at end of stream.
    fn next(&mut self, out: &mut Vec<f32>) -> Result<bool, String>;
    fn seek(&mut self, frame: u64) -> Result<(), String>;
}

pub const EXTENSIONS: &[&str] = &["flac", "wav", "aif", "aiff", "aifc", "m4a", "m4b", "mp4", "alac", "mp3", "aac", "ogg", "oga", "dsf", "opus", "wma", "ape", "wv", "dff", "tta", "caf", "mka"];

/// `dop`: pass DSD through as DSD-over-PCM rather than converting it.
pub fn open(path: &Path, dop: bool) -> Result<Box<dyn Source>, String> { open_as(path, dop, false) }
/// `wide`: keep every channel of a multichannel file instead of folding it to stereo.
pub fn open_as(path: &Path, dop: bool, wide: bool) -> Result<Box<dyn Source>, String> {
    if let Some(u) = path.to_str().filter(|s| s.starts_with("ao:net/")) {
        let r = REMOTE.get().ok_or("Streaming is not set up")?(u)?;
        return match sym::Sym::from(r.src, None, wide) { Ok(s) => Ok(Box::new(s)), Err(e) => { let p = (r.whole)()?; ffmpeg::Ffmpeg::open(&p, wide).map(|s| Box::new(s) as _).map_err(|f| format!("{e}; {f}")) } };
    }
    if let Some(s) = path.to_str().filter(|s| s.starts_with("ao:")) { return Ok(Box::new(synth::Synth::open(s)?)); }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "dsf" { return Ok(Box::new(dsf::Dsf::open(path, dop)?)); }
    if !path.exists() { return Err("File not found".into()); }
    match sym::Sym::open(path, wide) {
        Ok(s) => Ok(Box::new(s)),
        Err(e) => ffmpeg::Ffmpeg::open(path, wide).map(|s| Box::new(s) as _).map_err(|f| format!("{e}; {f}")),
    }
}

/// Channel counts with an agreed speaker order.
pub(crate) fn known(ch: u32) -> bool { matches!(ch, 3..=8 | 10 | 12) }
/// One DSD-over-PCM sample: alternating 0x05/0xFA marker, then 16 DSD bits, as an exact 24-bit float.
pub fn dop_sample(phase: bool, a: u8, b: u8) -> f32 {
    let m = if phase { 0x05u32 } else { 0xFA };
    let v = ((m << 24 | (a as u32) << 16 | (b as u32) << 8) as i32) >> 8;
    v as f32 / 8_388_608.0
}

/// Fold any channel layout to stereo without clipping. WAVE order: FL FR FC LFE BL BR SL SR.
pub(crate) fn fold(frame: &[f32]) -> [f32; 2] {
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    match frame.len() {
        0 => [0.0; 2],
        1 => [frame[0]; 2],
        2 => [frame[0], frame[1]],
        n => {
            let g = |i: usize| if i < n { frame[i] } else { 0.0 };
            let (c, sl, sr, w) = match n {
                3 => (g(2), 0.0, 0.0, 1.0 + H),
                4 => (0.0, g(2), g(3), 1.0 + H),
                5 => (g(2), g(3), g(4), 1.0 + 2.0 * H),
                6 | 7 => (g(2), g(4), g(5), 1.0 + 2.0 * H),
                _ => (g(2), g(4) + g(6), g(5) + g(7), 1.0 + 3.0 * H),
            };
            [(g(0) + H * (c + sl)) / w, (g(1) + H * (c + sr)) / w]
        }
    }
}
