//! Lyrics: embedded tags, `.lrc` files beside the track, then (only if allowed) LRCLIB.
use crate::{hash, primary_artist, scan::tag_of, store::cache_dir, Track};
use lofty::tag::ItemKey;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word { pub at: f64, pub end: f64, pub text: String }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line { pub at: f64, pub end: f64, pub text: String, /** second line sharing the timestamp, usually a translation */ pub sub: Option<String>, /** who sings it, when the file says */ pub voice: Option<String>, /** readings over parts of `text`, by byte range */ pub ruby: Vec<(usize, usize, String)>, /** empty unless the file has real word timings */ pub words: Vec<Word> }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics { pub lines: Vec<Line>, pub synced: bool, pub source: &'static str }
impl Lyrics {
    /// Index of the line being sung at `t`.
    pub fn at(&self, t: f64) -> Option<usize> { if !self.synced { return None; } self.lines.partition_point(|l| l.at <= t).checked_sub(1) }
}

/// Take readings written as `漢字[かんじ]` out of the text. Offsets are into the cleaned text.
fn ruby(s: &str) -> (String, Vec<(usize, usize, String)>) {
    let kanji = |c: char| matches!(c, '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}' | '\u{f900}'..='\u{faff}' | '々' | '〆' | 'ヶ');
    let (mut o, mut r, mut rest) = (String::new(), vec![], s);
    while let Some(i) = rest.find('[') {
        o.push_str(&rest[..i]);
        let base: usize = o.chars().rev().take_while(|c| kanji(*c)).map(|c| c.len_utf8()).sum();
        match rest[i..].find(']').filter(|_| base > 0) {
            Some(j) => { r.push((o.len() - base, o.len(), rest[i + 1..i + j].to_string())); rest = &rest[i + j + 1..]; }
            None => { o.push('['); rest = &rest[i + 1..]; }
        }
    }
    o.push_str(rest);
    (o, r)
}

fn stamp(s: &str) -> Option<f64> {
    let (m, r) = s.split_once(':')?;
    let m: f64 = m.trim().parse().ok()?;
    // mm:ss.xx, mm:ss,xx or mm:ss:xx
    let r = r.replacen(',', ".", 1).replacen(':', ".", 1);
    Some(m * 60.0 + r.trim().parse::<f64>().ok()?)
}

/// Some lyric sites hide Cyrillic look-alikes and odd spaces in Latin text. Put the real letters back,
/// word by word, and leave genuinely Cyrillic words alone.
fn tidy(text: &str) -> String {
    let fix = |c: char| match c { 'а' => 'a', 'е' => 'e', 'о' => 'o', 'р' => 'p', 'с' => 'c', 'у' => 'y', 'х' => 'x', 'і' => 'i', 'А' => 'A', 'В' => 'B', 'Е' => 'E', 'К' => 'K', 'М' => 'M', 'Н' => 'H', 'О' => 'O', 'Р' => 'P', 'С' => 'C', 'Т' => 'T', 'Х' => 'X', _ => c };
    let text: String = text.chars().map(|c| match c { '\u{2000}'..='\u{200a}' | '\u{205f}' | '\u{a0}' => ' ', _ => c }).collect();
    text.split_inclusive(|c: char| !c.is_alphabetic()).map(|w| if w.chars().any(|c| c.is_ascii_alphabetic()) && !w.is_ascii() { w.chars().map(fix).collect() } else { w.to_string() }).collect()
}

pub fn parse(text: &str, source: &'static str) -> Option<Lyrics> {
    let text = &tidy(text);
    let mut offset = 0.0;
    let mut lines: Vec<Line> = Vec::new();
    let mut plain = Vec::new();
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let (mut rest, mut times) = (raw.trim(), Vec::new());
        let mut voice = None;
        // "[>en] ..." translates the line above it.
        if let Some((_, t)) = rest.strip_prefix("[>").and_then(|r| r.split_once(']')) { if let Some(l) = lines.last_mut() { if l.sub.is_none() { l.sub = Some(t.trim().to_string()); } } continue; }
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            if let Some(t) = stamp(tag) { times.push(t); }
            else if let (Some(v), false) = (tag.strip_prefix("v:"), times.is_empty()) { voice = Some(v.trim().to_string()); }
            else if let Some(o) = tag.strip_prefix("offset:") { offset = o.trim().parse::<f64>().unwrap_or(0.0) / 1000.0; }
            else if !tag.contains(':') && times.is_empty() { break; }
            rest = after.trim_start();
        }
        if times.is_empty() { if !rest.is_empty() && !rest.starts_with('[') { plain.push(rest.to_string()); } else if raw.trim().is_empty() { plain.push(String::new()); } continue; }
        // Enhanced LRC: <mm:ss.xx>word <mm:ss.xx>word
        let mut words: Vec<Word> = Vec::new();
        let mut clean = String::new();
        let mut r = rest;
        let mut cur = None;
        while let Some(i) = r.find('<') {
            let Some(j) = r[i..].find('>').map(|j| i + j) else { break };
            let Some(t) = stamp(&r[i + 1..j]) else { clean.push_str(&r[..=j]); r = &r[j + 1..]; continue };
            push(&mut words, &mut clean, cur, &r[..i], t);
            cur = Some(t);
            r = &r[j + 1..];
        }
        push(&mut words, &mut clean, cur, r, f64::NAN);
        let (text, marks) = ruby(clean.trim());
        for t in &times {
            let shift = t - times[0];
            let w = words.iter().map(|w| Word { at: w.at + shift, end: w.end + shift, text: ruby(&w.text).0 }).collect();
            lines.push(Line { at: *t, end: f64::NAN, text: text.clone(), sub: None, voice: voice.clone(), ruby: marks.clone(), words: w });
        }
    }
    if lines.is_empty() {
        while plain.first().is_some_and(|l| l.is_empty()) { plain.remove(0); }
        while plain.last().is_some_and(|l| l.is_empty()) { plain.pop(); }
        return (!plain.is_empty()).then(|| Lyrics { lines: plain.into_iter().map(|text| Line { text, ..Default::default() }).collect(), synced: false, source });
    }
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut out: Vec<Line> = Vec::new();
    for l in lines {
        match out.last_mut() { Some(p) if (p.at - l.at).abs() < 0.005 && !p.text.is_empty() && !l.text.is_empty() && p.sub.is_none() => p.sub = Some(l.text), _ => out.push(l) }
    }
    // A positive offset means the lyrics should appear sooner.
    for l in &mut out { l.at = (l.at - offset).max(0.0); for w in &mut l.words { w.at -= offset; w.end -= offset; } }
    let n = out.len();
    for i in 0..n {
        let next = out.get(i + 1).map(|l| l.at).unwrap_or(out[i].at + 6.0);
        let l = &mut out[i];
        l.end = next;
        if let Some(w) = l.words.last_mut() { if !w.end.is_finite() { w.end = next.min(w.at + 1.2); } }
    }
    out.iter().any(|l| !l.text.is_empty()).then_some(Lyrics { lines: out, synced: true, source })
}
fn push(words: &mut Vec<Word>, clean: &mut String, at: Option<f64>, text: &str, until: f64) {
    if let Some(at) = at { if !text.trim().is_empty() { words.push(Word { at, end: until, text: text.to_string() }); } }
    clean.push_str(text);
}

/// Everything available offline.
pub fn local(t: &Track) -> Option<Lyrics> {
    if t.remote() { return std::fs::read_to_string(cache_file(t)).ok().and_then(|s| parse(&s, "LRCLIB")); }
    if let Some(l) = std::fs::read(t.path.with_extension("xlrc")).ok().and_then(|b| parse(&String::from_utf8_lossy(&b), ".xlrc file")) { return Some(l); }
    if let Some(l) = std::fs::read(t.path.with_extension("lrc")).ok().and_then(|b| parse(&String::from_utf8_lossy(&b), ".lrc file")) { return Some(l); }
    let emb = tag_of(&t.path).and_then(|(f, _)| f_tags(&f)).and_then(|s| parse(&s, "embedded"));
    if emb.as_ref().is_some_and(|l| l.synced) { return emb; }
    std::fs::read_to_string(cache_file(t)).ok().and_then(|s| parse(&s, "LRCLIB")).filter(|l| l.synced || emb.is_none()).or(emb)
}
fn f_tags(f: &lofty::file::TaggedFile) -> Option<String> {
    use lofty::file::TaggedFileExt;
    f.tags().iter().flat_map(|t| ["SYNCEDLYRICS", "LYRICS", "UNSYNCEDLYRICS"].into_iter().filter_map(|k| t.get_string(&ItemKey::Unknown(k.into())).map(str::to_string)).chain(t.get_string(&ItemKey::Lyrics).map(str::to_string)).collect::<Vec<_>>())
        .max_by_key(|s| (parse(s, "").is_some_and(|l| l.synced), s.len()))
}
fn cache_file(t: &Track) -> std::path::PathBuf { let d = cache_dir().join("lyrics"); let _ = std::fs::create_dir_all(&d); d.join(format!("{:016x}.lrc", hash(&format!("{}|{}", t.artist, t.title)))) }

/// Ask LRCLIB. Sends title, artist and duration, nothing else.
pub fn online(t: &Track) -> Result<Option<Lyrics>, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    let agent = ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(tls)).timeout(std::time::Duration::from_secs(12)).user_agent("desktop-music-player/0.1").build();
    // "Song (feat. X) [Remastered]" rarely matches; the bare title does.
    let title = t.title.split(['(', '[']).next().unwrap_or("").trim();
    let title = if title.is_empty() { &t.title } else { title };
    let who = primary_artist(&t.artist);
    // Asked before and not there: leave the service alone for a week.
    let miss = cache_file(t).with_extension("none");
    if miss.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|e| e.as_secs() < 7 * 86400) { return Ok(None); }
    let ask = |q: &[(&str, &str)]| -> Result<Vec<serde_json::Value>, String> {
        match agent.get("https://lrclib.net/api/search").query_pairs(q.iter().copied()).call() { Ok(r) => r.into_json().map_err(|e| e.to_string()), Err(ureq::Error::Status(404, _)) => Ok(vec![]), Err(e) => Err(e.to_string()) }
    };
    let mut v = ask(&[("track_name", title), ("artist_name", &who)])?;
    if v.is_empty() { v = ask(&[("q", &format!("{title} {who}"))])?; }
    v.retain(|x| x["trackName"].as_str().is_some_and(|n| { let (a, b) = (crate::norm(n), crate::norm(title)); a.contains(&b) || b.contains(&a) }));
    // Same recording means the same length: a different edit would drift out of sync.
    let best = v.iter().filter_map(|x| {
        let off = (x["duration"].as_f64()? - t.secs).abs();
        let s = x["syncedLyrics"].as_str().filter(|s| !s.is_empty() && off < 3.0);
        let text = s.or_else(|| x["plainLyrics"].as_str().filter(|s| !s.is_empty()))?;
        Some((s.is_none(), off, text))
    }).min_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
    let Some((_, _, text)) = best else { let _ = std::fs::write(&miss, b""); return Ok(None) };
    let _ = std::fs::write(cache_file(t), text);
    Ok(parse(text, "LRCLIB"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lrc_with_repeats_offset_and_translation() {
        let l = parse("[ti:x]\n[offset:500]\n[00:10.00][00:20.00]chorus\n[00:12.50]one\n[00:12.50]uno\n", "t").unwrap();
        assert!(l.synced);
        assert_eq!(l.lines.iter().map(|x| (x.at, x.text.as_str())).collect::<Vec<_>>(), [(9.5, "chorus"), (12.0, "one"), (19.5, "chorus")]);
        assert_eq!(l.lines[1].sub.as_deref(), Some("uno"));
        assert_eq!(l.at(12.1), Some(1)); assert_eq!(l.at(1.0), None);
    }
    #[test]
    fn enhanced_words() {
        let l = parse("[00:01.00]<00:01.00>Hello <00:01.50>big <00:02.00>world\n[00:04.00]x", "t").unwrap();
        let w = &l.lines[0].words;
        assert_eq!(l.lines[0].text, "Hello big world");
        assert_eq!((w.len(), w[0].end, w[2].at), (3, 1.5, 2.0));
        assert!((w[2].end - 3.2).abs() < 1e-9);
    }
    #[test]
    fn readings_voices_and_translations() {
        let l = parse("[00:01.00][v:A]<00:01.00>私[わたし]<00:01.50>の歌[うた]\n[>en]My song\n[00:03.00][v:B]plain [x]\n[00:05.00]end", "t").unwrap();
        let a = &l.lines[0];
        assert_eq!((a.text.as_str(), a.voice.as_deref(), a.sub.as_deref()), ("私の歌", Some("A"), Some("My song")));
        assert_eq!(a.ruby, [(0, 3, "わたし".to_string()), (6, 9, "うた".to_string())]);
        assert_eq!(a.words[1].text, "の歌"); assert_eq!(l.lines[1].text, "plain [x]");
    }
    #[test]
    fn lookalikes() { assert_eq!(tidy("forе I rеd\u{2005}Привет"), "fore I red Привет"); }
    #[test]
    fn plain_text() { let l = parse("a\n\nb\n", "t").unwrap(); assert!(!l.synced); assert_eq!(l.lines.len(), 3); }
}
