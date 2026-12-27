//! Artwork cache. Covers are de-duplicated by content and kept at two sizes; palettes drive the UI's light.
use crate::store::cache_dir;
use image::{imageops::FilterType, DynamicImage, RgbaImage};
use std::path::PathBuf;

pub const THUMB: u32 = 320;
pub const FULL: u32 = 1024;

fn file(key: u64, size: u32) -> PathBuf { let d = cache_dir().join("art"); let _ = std::fs::create_dir_all(&d); d.join(format!("{key:016x}-{size}.jpg")) }
fn key_of(b: &[u8]) -> u64 {
    // Length plus a sparse sample identifies a cover without hashing megabytes per track.
    let step = (b.len() / 8192).max(1);
    b.iter().step_by(step).fold(0xcbf2_9ce4_8422_2325 ^ b.len() as u64, |h, x| (h ^ *x as u64).wrapping_mul(0x0000_0100_0000_01b3)).max(1) & !GENERATED
}
fn square(i: &DynamicImage) -> DynamicImage { let (w, h) = (i.width(), i.height()); let s = w.min(h); i.crop_imm((w - s) / 2, (h - s) / 2, s, s) }

/// Cache a cover; returns its key, or 0 if it cannot be decoded.
pub fn store(bytes: &[u8]) -> u64 {
    let k = key_of(bytes);
    if file(k, THUMB).exists() && file(k, FULL).exists() { return k; }
    // Ignore the declared type: plenty of files label a JPEG as PNG.
    let Ok(img) = image::load_from_memory(bytes) else { return 0 };
    let sq = square(&img);
    for size in [FULL, THUMB] {
        let r = if sq.width() > size { sq.resize_exact(size, size, FilterType::CatmullRom) } else { sq.clone() }.to_rgb8();
        // Several workers may race on one cover: write aside, then rename.
        let tmp = file(k, size).with_extension(format!("{:?}", std::thread::current().id()));
        let ok = std::fs::File::create(&tmp).ok().and_then(|f| image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 92).encode_image(&r).ok());
        if ok.is_none() || std::fs::rename(&tmp, file(k, size)).is_err() { return 0; }
    }
    k
}
/// Keys with this bit set have no file: the sleeve is generated from the rest of the key.
pub const GENERATED: u64 = 1 << 63;

/// Pressed grooves lit from one side: a sleeve for tracks without artwork.
fn generate(key: u64, size: u32) -> RgbaImage {
    let r = |n: u32| ((key.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(n * 13)) >> 40) as f32 / 16_777_216.0;
    let (a, hue) = (r(1) * std::f32::consts::TAU, r(2));
    let (t0, t1) = (from_hsl(hue, 0.62, 0.55), from_hsl((hue + 0.09 + 0.12 * r(3)).fract(), 0.7, 0.42));
    let (cx, cy, rings, lobes) = (0.5 + a.cos() * 0.24, 0.5 + a.sin() * 0.24, 60.0 + 46.0 * r(4), (2.0 + 3.0 * r(5)).floor());
    RgbaImage::from_fn(size, size, |x, y| {
        let (dx, dy) = ((x as f32 + 0.5) / size as f32 - cx, (y as f32 + 0.5) / size as f32 - cy);
        let (d, ang) = (dx.hypot(dy), dy.atan2(dx));
        let g = 0.5 + 0.5 * (d * rings + 1.6 * (ang * lobes + a).sin()).sin();
        let sheen = (0.5 + 0.5 * (2.0 * (ang - a)).cos()).powi(4);
        let fall = (1.0 - d / 1.05).clamp(0.0, 1.0);
        let k = 0.10 + 0.24 * fall + g * (0.05 + 0.62 * sheen) * fall;
        image::Rgba([0, 1, 2, 3].map(|c| if c == 3 { 255 } else { ((t1[c] + (t0[c] - t1[c]) * fall) * k * 255.0 + 5.0).clamp(0.0, 255.0) as u8 }))
    })
}

/// The key of the generated sleeve for an album without artwork.
pub fn blank(album: &str) -> u64 { GENERATED | (crate::hash(album) >> 1) }
/// A cover as a JPEG file: the stored one, or a generated sleeve.
pub fn jpeg(key: u64, small: bool) -> Option<Vec<u8>> {
    if key == 0 { return None; }
    if key & GENERATED == 0 { return std::fs::read(file(key, if small { THUMB } else { FULL })).ok(); }
    let i = DynamicImage::ImageRgba8(generate(key, if small { THUMB } else { 640 })).to_rgb8();
    let mut o = Vec::new(); image::codecs::jpeg::JpegEncoder::new_with_quality(&mut o, 86).encode_image(&i).ok()?; Some(o)
}

/// Load at exactly `size` × `size`.
pub fn load(key: u64, size: u32) -> Option<RgbaImage> {
    if key & GENERATED != 0 { return Some(generate(key, size)); }
    let i = image::open(file(key, if size <= THUMB { THUMB } else { FULL })).ok()?;
    Some(if i.width() != size { i.resize_exact(size, size, FilterType::Triangle).to_rgba8() } else { i.to_rgba8() })
}
pub fn path(key: u64) -> Option<PathBuf> { (key != 0 && key & GENERATED == 0).then(|| file(key, FULL)).filter(|p| p.exists()) }

/// Colours the room is lit with, strongest first, in sRGB 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette { pub c: [[f32; 3]; 4], pub grey: bool }
impl Default for Palette { fn default() -> Self { Palette { c: [[0.36, 0.36, 0.40], [0.22, 0.22, 0.26], [0.30, 0.29, 0.28], [0.16, 0.16, 0.2]], grey: true } } }

pub fn palette(img: &RgbaImage) -> Palette {
    // Weighted hue histogram over a coarse sample; vivid mid-tones count most.
    let mut bins = [[0f32; 4]; 24];
    let mut mean = [0f32; 3];
    let step = (img.width() / 48).max(1);
    let mut n = 0.0;
    for y in (0..img.height()).step_by(step as usize) { for x in (0..img.width()).step_by(step as usize) {
        let p = img.get_pixel(x, y).0;
        let c = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0];
        for i in 0..3 { mean[i] += c[i]; }
        n += 1.0;
        let (h, s, l) = hsl(c);
        let w = s * s * (1.0 - (2.0 * l - 1.0).abs()).max(0.0) + 1e-5;
        let b = &mut bins[(h * 24.0) as usize % 24];
        for i in 0..3 { b[i] += c[i] * w; }
        b[3] += w;
    } }
    let score = |i: usize| bins[i][3] + 0.5 * (bins[(i + 1) % 24][3] + bins[(i + 23) % 24][3]);
    let mut order: Vec<usize> = (0..24).collect();
    order.sort_by(|a, b| score(*b).total_cmp(&score(*a)));
    let total: f32 = bins.iter().map(|b| b[3]).sum();
    if total / n < 0.012 {
        let m = (mean.iter().sum::<f32>() / 3.0 / n).clamp(0.12, 0.6);
        let g = |k: f32| [m * k, m * k * 0.99, m * k * 1.02];
        return Palette { c: [g(1.0), g(0.6), g(0.8), g(0.4)], grey: true };
    }
    let mut picks: Vec<usize> = Vec::new();
    // A bucket can score on its neighbours alone; one with no colour of its own is never picked.
    for i in order.into_iter().filter(|i| bins[*i][3] > 0.0) { if picks.iter().all(|p| { let d = (*p as i32 - i as i32).abs(); d.min(24 - d) >= 2 }) && (picks.is_empty() || score(i) > total * 0.03) { picks.push(i); } if picks.len() == 4 { break; } }
    let col = |i: usize| { let b = bins[i]; [b[0] / b[3], b[1] / b[3], b[2] / b[3]] };
    let first = col(picks[0]);
    let c = std::array::from_fn(|k| picks.get(k).map(|i| col(*i)).unwrap_or_else(|| { let d = 1.0 - 0.22 * k as f32; first.map(|x| x * d) }));
    Palette { c, grey: false }
}
pub fn hsl(c: [f32; 3]) -> (f32, f32, f32) {
    let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let (l, d) = ((mx + mn) / 2.0, mx - mn);
    if d < 1e-5 { return (0.0, 0.0, l); }
    let h = if mx == c[0] { ((c[1] - c[2]) / d).rem_euclid(6.0) } else if mx == c[1] { (c[2] - c[0]) / d + 2.0 } else { (c[0] - c[1]) / d + 4.0 };
    (h / 6.0, d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5), l)
}
pub fn from_hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h.rem_euclid(1.0) * 6.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
    let m = l - c / 2.0;
    [r + m, g + m, b + m]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_hue_beside_a_strong_one_is_never_a_colour() {
        // Two hues two buckets apart, nothing between them.
        let img = RgbaImage::from_fn(64, 64, |x, _| { let c = from_hsl(if x < 32 { 0.02 } else { 0.105 }, 0.9, 0.5); image::Rgba([(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255]) });
        assert!(palette(&img).c.iter().flatten().all(|x| x.is_finite()));
    }
}
