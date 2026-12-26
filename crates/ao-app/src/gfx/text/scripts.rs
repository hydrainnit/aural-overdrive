//! Writing systems the brand faces do not cover: which system font stands in, and which letters must stay together.
use cosmic_text::{fontdb, fontdb::{Stretch, Weight}, Fallback};
use unicode_script::{Script, UnicodeScript};

pub const JAPANESE: &str = if cfg!(windows) { "Yu Gothic UI" } else if cfg!(target_os = "macos") { "Hiragino Sans" } else { "Noto Sans CJK JP" };

#[cfg(target_os = "macos")]
const COMMON: &[&str] = &["Helvetica Neue", ".SF NS", "Arial Unicode MS", "Apple Color Emoji", "Apple Symbols", "Menlo"];
#[cfg(windows)]
const COMMON: &[&str] = &["Segoe UI", "Segoe UI Emoji", "Segoe UI Symbol", "Segoe UI Historic", "Arial"];
#[cfg(not(any(windows, target_os = "macos")))]
const COMMON: &[&str] = &["Noto Sans", "DejaVu Sans", "Noto Color Emoji", "Noto Sans Symbols"];

#[cfg(target_os = "macos")]
fn fonts(s: Script) -> &'static [&'static str] {
    use Script::*;
    match s {
        Tamil => &["Tamil Sangam MN", "InaiMathi", "Tamil MN"],
        Devanagari => &["Kohinoor Devanagari", "Devanagari Sangam MN"],
        Bengali => &["Kohinoor Bangla", "Bangla Sangam MN"],
        Gujarati => &["Kohinoor Gujarati", "Gujarati Sangam MN"],
        Telugu => &["Kohinoor Telugu", "Telugu Sangam MN"],
        Kannada => &["Noto Sans Kannada", "Kannada Sangam MN"],
        Malayalam => &["Malayalam Sangam MN", "Malayalam MN"],
        Gurmukhi => &["Gurmukhi Sangam MN", "Gurmukhi MN"],
        Oriya => &["Noto Sans Oriya", "Oriya Sangam MN"],
        Sinhala => &["Sinhala Sangam MN", "Sinhala MN"],
        Arabic => &["Geeza Pro"],
        Hebrew => &["Arial Hebrew", "Arial"],
        Thai => &["Thonburi", "Sukhumvit Set"],
        Lao => &["Lao Sangam MN", "Lao MN"],
        Khmer => &["Khmer Sangam MN", "Khmer MN"],
        Myanmar => &["Noto Sans Myanmar", "Myanmar Sangam MN"],
        Han | Bopomofo => &["PingFang SC", "Hiragino Sans GB", "Hiragino Sans"],
        Hiragana | Katakana => &["Hiragino Sans"],
        Hangul => &["Apple SD Gothic Neo"],
        Armenian => &["Noto Sans Armenian", "Mshtakan"],
        Georgian => &["Helvetica Neue", "Arial Unicode MS"],
        Ethiopic => &["Kefa"],
        Tibetan => &["Kailasa"],
        _ => &[],
    }
}
#[cfg(windows)]
fn fonts(s: Script) -> &'static [&'static str] {
    use Script::*;
    match s {
        Tamil | Devanagari | Bengali | Gujarati | Telugu | Kannada | Malayalam | Gurmukhi | Oriya | Sinhala => &["Nirmala UI", "Nirmala Text"],
        Arabic | Hebrew => &["Segoe UI", "Arial"],
        Thai | Lao | Khmer => &["Leelawadee UI"],
        Myanmar => &["Myanmar Text"],
        Han | Bopomofo => &["Microsoft YaHei UI", "Microsoft YaHei", "Yu Gothic UI"],
        Hiragana | Katakana => &["Yu Gothic UI", "Yu Gothic", "Meiryo UI"],
        Hangul => &["Malgun Gothic"],
        Ethiopic => &["Ebrima", "Nyala"],
        Tibetan => &["Microsoft Himalaya"],
        _ => &[],
    }
}
#[cfg(not(any(windows, target_os = "macos")))]
fn fonts(s: Script) -> &'static [&'static str] {
    use Script::*;
    match s {
        Tamil => &["Noto Sans Tamil"], Devanagari => &["Noto Sans Devanagari"], Bengali => &["Noto Sans Bengali"], Gujarati => &["Noto Sans Gujarati"], Telugu => &["Noto Sans Telugu"], Kannada => &["Noto Sans Kannada"],
        Malayalam => &["Noto Sans Malayalam"], Gurmukhi => &["Noto Sans Gurmukhi"], Arabic => &["Noto Sans Arabic"], Hebrew => &["Noto Sans Hebrew"], Thai => &["Noto Sans Thai"], Han | Hiragana | Katakana | Hangul => &["Noto Sans CJK SC"],
        _ => &[],
    }
}
const KNOWN: [Script; 24] = { use Script::*; [Tamil, Devanagari, Bengali, Gujarati, Telugu, Kannada, Malayalam, Gurmukhi, Oriya, Sinhala, Arabic, Hebrew, Thai, Lao, Khmer, Myanmar, Han, Bopomofo, Hiragana, Katakana, Hangul, Armenian, Georgian, Ethiopic] };

pub struct Scripts;
impl Fallback for Scripts {
    fn common_fallback(&self) -> &[&'static str] { COMMON }
    fn forbidden_fallback(&self) -> &[&'static str] { &[".LastResort"] }
    fn script_fallback(&self, s: Script, _: &str) -> &[&'static str] { fonts(s) }
}

/// Make every stand-in answer to both weights AO asks for, using the nearest cut the family really has.
pub fn file(db: &mut fontdb::Database) {
    let mut names: Vec<&str> = KNOWN.iter().flat_map(|s| fonts(*s)).chain(COMMON).copied().chain([JAPANESE]).collect();
    names.sort(); names.dedup();
    for n in names {
        let have: Vec<fontdb::FaceInfo> = db.faces().filter(|i| i.style == fontdb::Style::Normal && i.stretch == Stretch::Normal && i.families.iter().any(|f| f.0 == n)).cloned().collect();
        for w in [Weight::NORMAL, Weight::BOLD] {
            if have.iter().any(|i| i.weight == w) { continue; }
            if let Some(i) = have.iter().min_by_key(|i| (i.weight.0 as i32 - w.0 as i32).abs()) { db.push_face_info(fontdb::FaceInfo { weight: w, ..i.clone() }); }
        }
    }
}

/// Written without spaces between words, so a line may break or be timed between any two of its characters.
pub fn wide(c: char) -> bool { matches!(c as u32, 0x2E80..=0xABFF | 0xAC00..=0xDFFF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF) }
pub fn unspaced(c: char) -> bool { (wide(c) && c.script() != Script::Hangul) || matches!(c.script(), Script::Thai | Script::Lao | Script::Khmer | Script::Myanmar) }
/// Letters are joined by a stroke, so a word has to move as one piece.
pub fn joins(c: char) -> bool { matches!(c.script(), Script::Arabic | Script::Syriac | Script::Mongolian | Script::Nko | Script::Devanagari | Script::Bengali | Script::Gurmukhi) }

/// Reaches well above and below where Latin capitals do, so lines need more room between them.
pub fn tall(s: &str) -> bool { s.chars().any(|c| c.is_alphabetic() && !matches!(c.script(), Script::Latin | Script::Cyrillic | Script::Greek | Script::Common | Script::Inherited | Script::Han | Script::Hiragana | Script::Katakana | Script::Hangul)) }

/// Start of the piece of text around byte `at` that must not be pulled apart.
pub fn unit(s: &str, at: usize) -> usize {
    let mut at = at.min(s.len());
    while !s.is_char_boundary(at) { at -= 1; }
    let mark = match s[at..].chars().next() { Some(c) => c.script() == Script::Inherited, None => return at };
    let from = s[..at].char_indices().rev().take_while(|(_, c)| !c.is_whitespace()).last().map_or(at, |(i, _)| i);
    if s[at..].starts_with(joins) || (mark && s[from..].starts_with(joins)) { return from; }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn joined_words_stay_whole() {
        let s = "أنا بحبك";
        let i = s.find('ب').unwrap();
        assert_eq!(unit(s, s.len() - 2), i);
        assert_eq!(unit("abc", 2), 2);
        assert_eq!(unit("ab", 2), 2);
    }
}
