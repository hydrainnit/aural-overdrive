//! Discord Rich Presence over the local pipe of a running Discord app.
use crate::agent;
use crossbeam_channel::{unbounded, RecvTimeoutError, Sender};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, io::{Read, Write}, time::{Duration, Instant}};

/// AO as Discord knows it. This number is public; it names the app and its three pictures.
pub const APP: &str = "1586742239676342275";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Presence { pub on: bool, pub line1: String, pub line2: String, pub hover: String, pub cover: bool, pub elapsed: bool, pub paused: bool, pub badge: bool, pub button_label: String, pub button_url: String }
impl Default for Presence { fn default() -> Self { Presence { on: false, line1: "{title}".into(), line2: "{artist}".into(), hover: "{album} · {format}".into(), cover: true, elapsed: true, paused: true, badge: true, button_label: String::new(), button_url: String::new() } } }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playing { pub title: String, pub artist: String, pub album: String, pub year: u32, pub genre: String, pub format: String, pub path: String, pub output: String, pub lyric: String, pub preset: String, pub secs: f64, pub dur: f64, pub playing: bool }

/// Fill `{title}`-style fields. A field with nothing to say also takes the separator in front of it.
pub fn fill(t: &str, p: &Playing) -> String {
    let y = if p.year > 0 { p.year.to_string() } else { String::new() };
    let mut out: Vec<String> = vec![];
    for part in t.split(" · ") {
        let mut s = part.to_string(); let mut any = !part.contains('{');
        for (k, v) in [("title", &p.title), ("artist", &p.artist), ("album", &p.album), ("year", &y), ("genre", &p.genre), ("format", &p.format), ("path", &p.path), ("output", &p.output), ("lyric", &p.lyric), ("eq", &p.preset)] { let f = format!("{{{k}}}"); if s.contains(&f) { any |= !v.is_empty(); s = s.replace(&f, v); } }
        if any && !s.trim().is_empty() { out.push(s.trim().to_string()); }
    }
    let s = out.join(" · ");
    // Discord wants 2 to 128 characters.
    let s: String = s.chars().take(127).collect();
    if s.chars().count() == 1 { format!("{s} ") } else { s }
}
pub fn activity(c: &Presence, p: &Playing, cover: Option<&str>, now_ms: i64) -> Value {
    let mut a = json!({ "type": 2, "status_display_type": 2 });
    for (k, t) in [("details", &c.line1), ("state", &c.line2)] { let s = fill(t, p); if !s.is_empty() { a[k] = s.into(); } }
    let hover = fill(&c.hover, p);
    // AO's own mark stands in when there is no cover to show.
    a["assets"]["large_image"] = cover.unwrap_or("logo").into();
    if !hover.is_empty() { a["assets"]["large_text"] = hover.into(); }
    if c.badge { a["assets"]["small_image"] = if p.playing { "playing" } else { "paused" }.into(); a["assets"]["small_text"] = if !p.playing { "Paused".to_string() } else if p.path.is_empty() { "Playing".into() } else { p.path.clone() }.into(); }
    if c.elapsed && p.playing { let s = now_ms - (p.secs * 1000.0) as i64; a["timestamps"] = json!({ "start": s, "end": s + (p.dur * 1000.0) as i64 }); }
    if !c.button_label.trim().is_empty() && c.button_url.starts_with("https://") { a["buttons"] = json!([{ "label": c.button_label.chars().take(32).collect::<String>(), "url": c.button_url }]); }
    a
}

#[cfg(unix)]
type Pipe = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Pipe = std::fs::File;
fn open() -> Option<Pipe> {
    #[cfg(unix)]
    { let d = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP"].iter().find_map(std::env::var_os).unwrap_or("/tmp".into()); (0..10).find_map(|i| { let p = Pipe::connect(std::path::Path::new(&d).join(format!("discord-ipc-{i}"))).ok()?; p.set_read_timeout(Some(Duration::from_secs(4))).ok()?; Some(p) }) }
    #[cfg(windows)]
    { (0..10).find_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok()) }
}
fn put(p: &mut impl Write, op: u32, v: &Value) -> std::io::Result<()> { let b = v.to_string(); let mut m = Vec::with_capacity(b.len() + 8); m.extend(op.to_le_bytes()); m.extend((b.len() as u32).to_le_bytes()); m.extend(b.as_bytes()); p.write_all(&m) }
fn take(p: &mut impl Read) -> std::io::Result<Value> { let mut h = [0u8; 8]; p.read_exact(&mut h)?; let n = u32::from_le_bytes(h[4..].try_into().unwrap()) as usize; if n > 1 << 20 { return Err(std::io::ErrorKind::InvalidData.into()); } let mut b = vec![0; n]; p.read_exact(&mut b)?; Ok(serde_json::from_slice(&b).unwrap_or_default()) }

/// Discord shows pictures by web address only, so the cover is looked up in Apple's public catalogue.
fn cover(p: &Playing) -> Option<String> {
    let v: Value = agent(8).get("https://itunes.apple.com/search").query("media", "music").query("entity", "song").query("limit", "5").query("term", &format!("{} {}", p.title, p.artist)).call().ok()?.into_json().ok()?;
    let r = v["results"].as_array()?;
    let n = |s: &str| ao_library::norm(s);
    let hit = r.iter().find(|x| n(x["collectionName"].as_str().unwrap_or("")).starts_with(&n(&p.album))).or(r.first())?;
    Some(hit["artworkUrl100"].as_str()?.replace("100x100", "512x512"))
}

pub enum Msg { Set(Presence, Option<Playing>) }
/// Runs for the life of the app; says how it is going through `note`.
pub fn start(note: impl Fn(String) + Send + 'static) -> Sender<Msg> {
    let (tx, rx) = unbounded::<Msg>();
    std::thread::Builder::new().name("ao-discord".into()).spawn(move || {
        let mut pipe: Option<Pipe> = None;
        let (mut want, mut dirty, mut tried, mut sent): (Option<(Presence, Option<Playing>)>, bool, Option<Instant>, Option<Instant>) = (None, false, None, None);
        let mut covers: HashMap<String, Option<String>> = HashMap::new();
        let mut last = String::new();
        let mut say = |s: &str| if last != s { last = s.into(); note(s.into()); };
        loop {
            match rx.recv_timeout(Duration::from_secs(2)) { Ok(Msg::Set(c, p)) => { want = Some((c, p)); dirty = true; while let Ok(Msg::Set(c, p)) = rx.try_recv() { want = Some((c, p)); } } Err(RecvTimeoutError::Timeout) => {} Err(_) => return }
            let Some((c, p)) = &want else { continue };
            if !c.on { if let Some(mut p) = pipe.take() { let _ = put(&mut p, 1, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": null }, "nonce": "0" })); } say("Off"); continue; }
            if pipe.is_none() && tried.is_none_or(|t| t.elapsed().as_secs() > 15) {
                tried = Some(Instant::now());
                match open() {
                    None => say("Discord is not running"),
                    Some(mut p) => { let r = put(&mut p, 0, &json!({ "v": 1, "client_id": APP })).and_then(|_| take(&mut p)); match r { Ok(v) if v["evt"] == "READY" => { say(&format!("Connected as {}", v["data"]["user"]["username"].as_str().unwrap_or("you"))); pipe = Some(p); dirty = true; } _ => say("Discord did not answer. AO will try again"), } }
                }
            }
            // Discord takes about five updates in twenty seconds.
            if !dirty || pipe.is_none() || sent.is_some_and(|t| t.elapsed() < Duration::from_millis(3500)) { continue; }
            let show = p.as_ref().filter(|p| p.playing || c.paused);
            let art = show.filter(|_| c.cover).and_then(|p| covers.entry(format!("{}|{}", p.artist, p.album)).or_insert_with(|| cover(p)).clone());
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
            let v = show.map(|p| activity(c, p, art.as_deref(), now)).unwrap_or(Value::Null);
            let q = pipe.as_mut().unwrap();
            let ok = put(q, 1, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": v }, "nonce": crate::random(8) })).and_then(|_| take(q));
            sent = Some(Instant::now()); dirty = false;
            if ok.is_err() { pipe = None; dirty = true; say("Discord closed the connection"); }
        }
    }).expect("thread");
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn templates_and_activity() {
        let p = Playing { title: "Song".into(), artist: "Me".into(), format: "FLAC 24/96".into(), secs: 10.0, dur: 100.0, playing: true, ..Default::default() };
        assert_eq!(fill("{album} · {format} · hi", &p), "FLAC 24/96 · hi");
        let a = activity(&Presence::default(), &p, Some("u"), 1_000_000);
        assert_eq!((a["details"].as_str(), a["timestamps"]["start"].as_i64(), a["timestamps"]["end"].as_i64()), (Some("Song"), Some(990_000), Some(1_090_000)));
        assert!(a.get("buttons").is_none());
        assert_eq!((a["assets"]["large_image"].as_str(), activity(&Presence::default(), &p, None, 0)["assets"]["large_image"].as_str()), (Some("u"), Some("logo")));
        let mut b = vec![]; put(&mut b, 1, &json!({"a":1})).unwrap(); assert_eq!(take(&mut &b[..]).unwrap()["a"], 1);
    }
    /// Shows a song on the Discord app that is running here for ten seconds: `cargo test real_discord -- --nocapture --ignored`
    #[test]
    #[ignore]
    fn real_discord() {
        let mut d = open().expect("Discord is not running");
        put(&mut d, 0, &json!({ "v": 1, "client_id": APP })).unwrap();
        assert_eq!(take(&mut d).unwrap()["evt"], "READY");
        let mut say = |a: Value| { put(&mut d, 1, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": a }, "nonce": "1" })).unwrap(); let r = take(&mut d).unwrap(); println!("DISCORD {}", r); assert_ne!(r["evt"], "ERROR"); };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let p = Playing { title: "Undertow".into(), artist: "Low Orbit Choir".into(), album: "Tidewater".into(), format: "FLAC 24/96".into(), path: "Bit-perfect".into(), secs: 61.0, dur: 257.0, playing: true, ..Default::default() };
        say(activity(&Presence::default(), &p, None, now)); std::thread::sleep(Duration::from_secs(5));
        say(activity(&Presence::default(), &Playing { playing: false, ..p }, None, now)); std::thread::sleep(Duration::from_secs(5));
        say(Value::Null);
        let c = cover(&Playing { title: "Get Lucky".into(), artist: "Daft Punk".into(), album: "Random Access Memories".into(), ..Default::default() }); println!("COVER {c:?}"); assert!(c.is_some());
    }
}
