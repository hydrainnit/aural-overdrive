//! Reading and writing playlists: M3U, PLS, XSPF, AO's own JSON, and the CSV files that playlist services export.
use crate::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry { pub path: Option<PathBuf>, pub title: String, pub artist: String, pub album: String, pub secs: f64 }

/// One CSV record per item, honouring quotes, doubled quotes and line breaks inside quotes.
pub fn csv(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let head = text.lines().next().unwrap_or("");
    let sep = [',', ';', '\t'].into_iter().max_by_key(|c| head.matches(*c).count()).unwrap_or(',');
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if quoted { if c == '"' { if it.peek() == Some(&'"') { cell.push('"'); it.next(); } else { quoted = false; } } else { cell.push(c); } }
        else if c == '"' && cell.is_empty() { quoted = true; }
        else if c == sep { row.push(std::mem::take(&mut cell)); }
        else if c == '\n' { row.push(std::mem::take(&mut cell).trim_end_matches('\r').to_string()); rows.push(std::mem::take(&mut row)); }
        else { cell.push(c); }
    }
    if !cell.is_empty() || !row.is_empty() { row.push(cell); rows.push(row); }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    rows
}
fn from_csv(text: &str) -> Vec<Entry> {
    let rows = csv(text);
    let Some(head) = rows.first() else { return vec![] };
    let head: Vec<String> = head.iter().map(|h| h.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()).collect();
    // The names used by the common exporters, most specific first.
    let col = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    let title = col(&["trackname", "title", "songname", "tracktitle", "song", "track", "name"]);
    let artist = col(&["artistnames", "artistname", "artist", "artists", "trackartist", "albumartistnames", "albumartist"]);
    let album = col(&["albumname", "album", "albumtitle", "release"]);
    let ms = col(&["trackdurationms", "durationms"]);
    let dur = col(&["duration", "length", "time"]);
    let path = col(&["path", "file", "filename", "location"]);
    let Some(title) = title else { return vec![] };
    rows[1..].iter().map(|r| {
        let g = |i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
        let secs = g(ms).parse::<f64>().map(|m| m / 1000.0).unwrap_or_else(|_| { let d = g(dur); d.split(':').try_fold(0.0, |a, p| p.parse::<f64>().map(|v| a * 60.0 + v)).unwrap_or(0.0) });
        Entry { path: Some(g(path)).filter(|p| !p.is_empty()).map(PathBuf::from), title: g(Some(title)), artist: g(artist), album: g(album), secs }
    }).filter(|e| !e.title.is_empty() || e.path.is_some()).collect()
}
fn unescape(s: &str) -> String { s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&") }
fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn unpercent(s: &str) -> String {
    let b = s.as_bytes(); let (mut o, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() { if b[i] == b'%' { if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(v); i += 3; continue; } } o.push(b[i]); i += 1; }
    String::from_utf8_lossy(&o).into_owned()
}
fn percent(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~:".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn locate(s: &str, base: &Path) -> PathBuf {
    let s = s.trim();
    let p = match s.strip_prefix("file://") { Some(r) => { let u = unpercent(r); let u = u.strip_prefix("localhost").unwrap_or(&u).to_string(); PathBuf::from(if u.as_bytes().get(2) == Some(&b':') { u[1..].to_string() } else { u }) } None => PathBuf::from(if cfg!(windows) { s.to_string() } else { s.replace('\\', "/") }) };
    if p.is_absolute() { p } else { base.join(p) }
}
fn tag<'a>(s: &'a str, n: &str) -> Option<&'a str> { let a = s.find(&format!("<{n}>"))? + n.len() + 2; Some(&s[a..a + s[a..].find(&format!("</{n}>"))?]) }

/// Read any supported playlist. Relative paths are taken from the playlist's own folder.
pub fn read(file: &Path) -> Result<Vec<Entry>, String> {
    let b = std::fs::read(file).map_err(|e| e.to_string())?;
    let text = if b.starts_with(&[0xff, 0xfe]) { String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { String::from_utf8(b).unwrap_or_else(|e| e.into_bytes().iter().map(|c| *c as char).collect()) };
    let base = file.parent().unwrap_or(Path::new("")).to_path_buf();
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let v = match ext.as_str() {
        "csv" | "tsv" | "txt" => { let v = from_csv(&text); if v.is_empty() { text.lines().filter_map(|l| l.split_once(" - ")).map(|(a, t)| Entry { artist: a.trim().into(), title: t.trim().into(), ..Default::default() }).collect() } else { v } }
        "pls" => { let mut v = vec![]; for l in text.lines() { if let Some((k, x)) = l.split_once('=') { let k = k.trim().to_lowercase(); if k.starts_with("file") { v.push(Entry { path: Some(locate(x, &base)), ..Default::default() }); } else if k.starts_with("title") { if let Some(e) = v.last_mut() { split_name(e, x); } } } } v }
        "xspf" => text.split("<track>").skip(1).map(|t| Entry { path: tag(t, "location").map(|l| locate(&unescape(l), &base)), title: tag(t, "title").map(unescape).unwrap_or_default(), artist: tag(t, "creator").map(unescape).unwrap_or_default(), album: tag(t, "album").map(unescape).unwrap_or_default(), secs: tag(t, "duration").and_then(|d| d.trim().parse::<f64>().ok()).unwrap_or(0.0) / 1000.0 }).collect(),
        "json" => { let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?; v["tracks"].as_array().ok_or("This JSON file is not a playlist")?.iter().map(|t| { let s = |k: &str| t[k].as_str().unwrap_or("").to_string(); Entry { path: t["path"].as_str().map(PathBuf::from), title: s("title"), artist: s("artist"), album: s("album"), secs: t["secs"].as_f64().unwrap_or(0.0) } }).collect() }
        _ => { let mut v = vec![]; let mut info = Entry::default(); for l in text.lines() { let l = l.trim(); if let Some(x) = l.strip_prefix("#EXTINF:") { if let Some((d, n)) = x.split_once(',') { info.secs = d.split_whitespace().next().and_then(|d| d.parse().ok()).unwrap_or(0.0); split_name(&mut info, n); } } else if !l.is_empty() && !l.starts_with('#') { info.path = Some(locate(l, &base)); v.push(std::mem::take(&mut info)); } } v }
    };
    if v.is_empty() { Err("No tracks found in that file".into()) } else { Ok(v) }
}
fn split_name(e: &mut Entry, n: &str) { match n.split_once(" - ") { Some((a, t)) => { e.artist = a.trim().into(); e.title = t.trim().into(); } None => e.title = n.trim().into() } }

/// "Song (feat. X) - Remastered 2011" and "Song" are the same song.
fn bare(s: &str) -> String { let l = s.to_lowercase(); let l = l.split(['(', '[']).next().filter(|x| !x.trim().is_empty()).unwrap_or(&l).to_string(); let l = l.split(" - ").next().unwrap_or(&l).to_string(); norm(l.split(" feat").next().unwrap_or(&l)) }

/// Find each entry in the library. Returns the tracks in order and the names that were not found.
pub fn resolve(lib: &Library, v: &[Entry]) -> (Vec<TrackId>, Vec<String>) {
    let mut by: std::collections::HashMap<String, Vec<&Track>> = Default::default();
    for t in &lib.tracks { by.entry(bare(&t.title)).or_default().push(t); }
    let paths: std::collections::HashMap<&Path, TrackId> = lib.tracks.iter().map(|t| (t.path.as_path(), t.id)).collect();
    let files: std::collections::HashMap<String, TrackId> = lib.tracks.iter().filter_map(|t| Some((t.path.file_name()?.to_str()?.to_lowercase(), t.id))).collect();
    let (mut ok, mut no) = (vec![], vec![]);
    for e in v {
        let hit = e.path.as_deref().and_then(|p| paths.get(p).copied()).or_else(|| {
            let who: Vec<String> = e.artist.split([',', ';', '&']).map(norm).filter(|x| !x.is_empty()).collect();
            by.get(&bare(&e.title)).and_then(|c| c.iter().filter_map(|t| {
                let a = norm(&t.artist);
                let same = who.is_empty() || who.iter().any(|w| a.contains(w.as_str()) || w.contains(&a));
                if !same { return None; }
                let off = if e.secs > 0.0 { (t.secs - e.secs).abs() } else { 0.0 };
                Some((off as i64 + if norm(&t.album) == norm(&e.album) { 0 } else { 8 } + if norm(&t.title) == norm(&e.title) { 0 } else { 4 }, t.id))
            }).min().map(|x| x.1))
        }).or_else(|| e.path.as_deref().and_then(|p| p.file_name()?.to_str()).and_then(|n| files.get(&n.to_lowercase()).copied()));
        match hit { Some(i) => ok.push(i), None => no.push(if e.title.is_empty() { e.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default() } else if e.artist.is_empty() { e.title.clone() } else { format!("{} - {}", e.artist, e.title) }) }
    }
    (ok, no)
}

/// Write a playlist in the format the extension asks for (M3U8 when unknown).
pub fn write(file: &Path, name: &str, tracks: &[&Track]) -> Result<(), String> {
    let q = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let text = match ext.as_str() {
        "csv" => std::iter::once("Track Name,Artist Name(s),Album Name,Track Duration (ms),Path".to_string()).chain(tracks.iter().map(|t| format!("{},{},{},{},{}", q(&t.title), q(&show_artists(&t.artist)), q(&t.album), (t.secs * 1000.0) as u64, q(&t.path.to_string_lossy())))).collect::<Vec<_>>().join("\n") + "\n",
        "xspf" => format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<playlist version=\"1\" xmlns=\"http://xspf.org/ns/0/\">\n<title>{}</title>\n<trackList>\n{}</trackList>\n</playlist>\n", escape(name), tracks.iter().map(|t| format!("<track><location>file://{}{}</location><title>{}</title><creator>{}</creator><album>{}</album><duration>{}</duration></track>\n", if cfg!(windows) { "/" } else { "" }, percent(&t.path.to_string_lossy().replace('\\', "/")), escape(&t.title), escape(&show_artists(&t.artist)), escape(&t.album), (t.secs * 1000.0) as u64)).collect::<String>()),
        "json" => serde_json::to_string_pretty(&serde_json::json!({ "name": name, "tracks": tracks.iter().map(|t| serde_json::json!({ "title": t.title, "artist": t.artist, "album": t.album, "secs": t.secs, "path": t.path })).collect::<Vec<_>>() })).map_err(|e| e.to_string())?,
        _ => format!("#EXTM3U\n#PLAYLIST:{name}\n{}", tracks.iter().map(|t| format!("#EXTINF:{},{} - {}\n{}\n", t.secs.round() as i64, show_artists(&t.artist), t.title, t.path.display())).collect::<String>()),
    };
    std::fs::write(file, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lib() -> Library { let t = |id, ti: &str, a: &str, al: &str, s| Track { id, title: ti.into(), artist: a.into(), album: al.into(), secs: s, path: format!("/m/{id}, \"x\" & y.flac").into(), ..Default::default() }; Library::build(vec![t(1, "Halo (feat. Z)", "Beyonce;Z", "One", 200.0), t(2, "Halo", "Other", "Two", 180.0), t(3, "Señorita, \"Live\"", "S & C", "Three", 191.0)]) }
    #[test]
    fn service_csv_matches_by_name() {
        let c = "\u{feff}\"Track URI\",\"Track Name\",\"Artist Name(s)\",\"Album Name\",\"Track Duration (ms)\"\r\n\"u\",\"Halo - Remastered\",\"Beyonce, Z\",\"One\",\"200500\"\r\n\"u\",\"Not, \"\"here\"\"\",\"Q\",\"\",\"1\"\r\n";
        let v = from_csv(c); assert_eq!(v.len(), 2); assert_eq!(v[1].title, "Not, \"here\""); assert_eq!(v[0].secs, 200.5);
        assert_eq!(resolve(&lib(), &v), (vec![1], vec!["Q - Not, \"here\"".to_string()]));
    }
    #[test]
    fn every_format_round_trips() {
        let l = lib(); let d = std::env::temp_dir().join(format!("ao-lists-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        let ids = [3u64, 1, 2]; let t: Vec<&Track> = ids.iter().map(|i| l.get(*i).unwrap()).collect();
        for e in ["m3u8", "csv", "xspf", "json"] { let f = d.join(format!("a.{e}")); write(&f, "Mix & match", &t).unwrap(); let (ok, no) = resolve(&l, &read(&f).unwrap()); assert_eq!((ok, no.len()), (ids.to_vec(), 0), "{e}"); }
        std::fs::remove_dir_all(d).unwrap();
    }
}
