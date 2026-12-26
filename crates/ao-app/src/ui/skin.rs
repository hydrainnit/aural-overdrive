//! Overdrive Skins, read from the brand's own token file.
use crate::gfx::Rgba;
use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub struct Skin { pub light: bool, pub bg: Rgba, pub raised: Rgba, pub glass: Rgba, pub border: Rgba, pub ink: Rgba, pub ink2: Rgba, pub ink3: Rgba, pub accent: Rgba, pub on_accent: Rgba, pub good: Rgba, pub warn: Rgba, pub bad: Rgba, pub eligible: Rgba, pub edge: (f32, f32), pub edge_rgb: [f32; 3] }

pub const SKINS: &[(&str, &str)] = &[("nightshift", "Nightshift"), ("graphite", "Graphite"), ("deepCurrent", "Deep Current"), ("overdriveBlue", "Overdrive Blue"), ("redline", "Redline"), ("ember", "Ember"), ("daylight", "Daylight"), ("bloom", "Bloom"),
    ("valve", "Valve"), ("phosphor", "Phosphor"), ("violet", "Violet Hour"), ("verdigris", "Verdigris"), ("rosewood", "Rosewood"), ("oled", "Carbon"), ("ivory", "Ivory"), ("glacier", "Glacier")];

/// Skins that grew after the brand file: ground, raised, ink, accent, text on the accent.
const GROWN: &[(&str, bool, [&str; 5])] = &[
    ("valve", false, ["#120A05FF", "#1E120AFF", "#FBEFE2FF", "#FFA24CFF", "#1A0E05FF"]), ("phosphor", false, ["#030A06FF", "#08150EFF", "#DDF7E6FF", "#5CF29AFF", "#03140AFF"]),
    ("violet", false, ["#0D0817FF", "#171026FF", "#F0EAFBFF", "#B69CFFFF", "#130A26FF"]), ("verdigris", false, ["#05100FFF", "#0B1B19FF", "#E6F4F1FF", "#6FD6C3FF", "#04201BFF"]),
    ("rosewood", false, ["#14080AFF", "#211013FF", "#FAECECFF", "#FF9A94FF", "#260B0CFF"]), ("oled", false, ["#000000FF", "#0A0A0AFF", "#FFFFFFFF", "#FFFFFFFF", "#000000FF"]),
    ("ivory", true, ["#F6F0E4FF", "#FFFBF2FF", "#2A2118FF", "#7A4A1DFF", "#FFF9EEFF"]), ("glacier", true, ["#EAF1F5FF", "#FAFDFFFF", "#10222DFF", "#0B5C86FF", "#F4FBFFFF"])];
fn grown(key: &str) -> Option<Skin> {
    let (_, light, c) = GROWN.iter().find(|g| g.0 == key)?;
    let [bg, raised, ink, accent, on_accent] = c.map(hex);
    let base = load(if *light { "daylight" } else { "nightshift" });
    let soft = |k: f32| { let mut c = mix(bg, ink, k); c[3] = 1.0; c };
    Some(Skin { light: *light, bg, raised, glass: a(raised, 0.72), border: a(ink, 0.08), ink, ink2: soft(0.70), ink3: soft(0.54), accent, on_accent, ..base })
}
pub fn luma(c: Rgba) -> f32 { let f = |x: f32| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }; 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]) }
/// The same hue, moved in lightness until it reads clearly on this skin.
pub fn readable(s: &Skin, c: [f32; 3]) -> Rgba {
    let (h, sat, mut l) = ao_library::art::hsl(c);
    let sat = sat.min(0.95);
    let g = luma(s.bg);
    for _ in 0..40 {
        let x = ao_library::art::from_hsl(h, sat, l); let x = [x[0], x[1], x[2], 1.0]; let y = luma(x);
        if (y.max(g) + 0.05) / (y.min(g) + 0.05) >= 5.0 { return x; }
        l = (l + if s.light { -0.02 } else { 0.02 }).clamp(0.0, 1.0);
    }
    s.ink
}
/// Give the skin another accent, with text on it that stays legible.
pub fn tint(mut s: Skin, c: [f32; 3]) -> Skin { s.accent = readable(&s, c); s.on_accent = if luma(s.accent) > 0.22 { [0.03, 0.03, 0.04, 1.0] } else { [1.0, 1.0, 1.0, 1.0] }; s }

fn hex(s: &str) -> Rgba {
    let n = |i: usize| s.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(255) as f32 / 255.0;
    [n(1), n(3), n(5), n(7)]
}
pub fn load(key: &str) -> Skin {
    if let Some(s) = grown(key) { return s; }
    static TOK: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let t = TOK.get_or_init(|| serde_json::from_str(include_str!("../../../../assets/brand/ao.tokens.json")).expect("brand tokens"));
    let v = &t["skin"][key]["$value"];
    let v = if v.is_object() { v } else { &t["skin"]["nightshift"]["$value"] };
    let c = |k: &str| hex(v[k].as_str().unwrap_or("#FFFFFF"));
    let (et, eb) = (c("edgeTop"), c("edgeBottom"));
    Skin { light: v["scheme"] == "light", bg: c("background"), raised: c("raised"), glass: c("glass"), border: c("border"), ink: c("textPrimary"), ink2: c("textSecondary"), ink3: c("textTertiary"), accent: c("accent"), on_accent: c("onAccent"),
        good: c("success"), warn: c("warning"), bad: c("error"), eligible: c("eligible"), edge: (et[3], eb[3]), edge_rgb: [et[0], et[1], et[2]] }
}
pub fn a(c: Rgba, k: f32) -> Rgba { [c[0], c[1], c[2], c[3] * k] }
pub fn mix(x: Rgba, y: Rgba, t: f32) -> Rgba { std::array::from_fn(|i| x[i] + (y[i] - x[i]) * t) }
