//! Subsonic-compatible servers (Navidrome, Gonic, Airsonic…) and Jellyfin. Their music joins the library
//! and is streamed at original quality: playback starts while the file is still arriving.
use crate::{agent, md5, plain, random};
use ao_library::{art, hash, store, Track};
use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, fs::File, io::{Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}, sync::{Arc, Weak}, time::Duration};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Kind { #[default] Subsonic, Jellyfin }
/// `token` is never the password: a salted digest for Subsonic, an access token for Jellyfin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Server { pub id: String, pub kind: Kind, pub name: String, pub url: String, pub user: String, pub token: String, pub salt: String, pub on: bool }

static ALL: Mutex<Vec<Server>> = Mutex::new(Vec::new());
pub fn load() -> Vec<Server> { let v: Vec<Server> = store::load("servers.json"); *ALL.lock() = v.clone(); v }
pub fn save(v: &[Server]) {
    *ALL.lock() = v.to_vec();
    store::save("servers.json", &v);
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(store::data_dir().join("servers.json"), std::fs::Permissions::from_mode(0o600)); }
}
fn tidy(url: &str) -> String { let u = url.trim().trim_end_matches('/'); if u.contains("://") { u.into() } else { format!("http://{u}") } }

impl Server {
    fn sub(&self, method: &str, q: &[(&str, &str)]) -> ureq::Request {
        let r = agent(30).get(&format!("{}/rest/{method}", self.url)).query("u", &self.user).query("t", &self.token).query("s", &self.salt).query("v", "1.16.1").query("c", "AuralOverdrive").query("f", "json");
        q.iter().fold(r, |r, (k, v)| r.query(k, v))
    }
    fn sub_json(&self, method: &str, q: &[(&str, &str)]) -> Result<Value, String> {
        let v: Value = self.sub(method, q).call().map_err(plain)?.into_json().map_err(|_| "That address is not a Subsonic server".to_string())?;
        let r = &v["subsonic-response"];
        match r["status"].as_str() { Some("ok") => Ok(r.clone()), Some(_) => Err(r["error"]["message"].as_str().unwrap_or("The server refused").into()), None => Err("That address is not a Subsonic server".into()) }
    }
    fn auth(&self) -> String { format!("MediaBrowser Client=\"Aural Overdrive\", Device=\"Desktop\", DeviceId=\"{}\", Version=\"1.0\"{}", self.id, if self.token.is_empty() { String::new() } else { format!(", Token=\"{}\"", self.token) }) }
    fn jf(&self, path: &str) -> ureq::Request { agent(30).get(&format!("{}{path}", self.url)).set("Authorization", &self.auth()) }

    /// Check the address and sign in. The password is used once here and not kept.
    pub fn connect(kind: Kind, url: &str, user: &str, pass: &str) -> Result<Server, String> {
        let url = tidy(url);
        let mut s = Server { id: random(4), kind, name: url.split("://").nth(1).unwrap_or(&url).split(['/', ':']).next().unwrap_or("Server").into(), url, user: user.trim().into(), on: true, ..Default::default() };
        match kind {
            Kind::Subsonic => { s.salt = random(8); s.token = md5(&format!("{pass}{}", s.salt)); let v = s.sub_json("ping.view", &[])?; if let Some(t) = v["type"].as_str() { let mut c = t.chars(); s.name = c.next().map(|x| x.to_uppercase().collect::<String>() + c.as_str()).unwrap_or(s.name); } }
            Kind::Jellyfin => {
                let v: Value = agent(20).post(&format!("{}/Users/AuthenticateByName", s.url)).set("Authorization", &s.auth()).send_json(json!({ "Username": s.user, "Pw": pass })).map_err(plain)?.into_json().map_err(|_| "That address is not a Jellyfin server".to_string())?;
                s.token = v["AccessToken"].as_str().ok_or("Jellyfin gave no access token")?.into();
                s.salt = v["User"]["Id"].as_str().unwrap_or("").into();
                s.name = "Jellyfin".into();
            }
        }
        Ok(s)
    }
    /// Everything on the server, as library tracks.
    pub fn sync(&self, told: &(dyn Fn(usize) + Sync)) -> Result<Vec<Track>, String> {
        let mut out: Vec<(Track, String)> = vec![];
        let make = |id: &str| Track { id: hash(&format!("{}/{id}", self.id)), path: format!("ao:net/{}/{id}", self.id).into(), added: ao_library::history::now(), disc_no: 1, channels: 2, ..Default::default() };
        let lossy = |c: &str| !matches!(c, "FLAC" | "ALAC" | "WAV" | "AIFF" | "AIF" | "APE" | "WV" | "PCM" | "DSF" | "WAVPACK");
        match self.kind {
            Kind::Subsonic => {
                let mut albums: Vec<String> = vec![];
                loop {
                    let v = self.sub_json("getAlbumList2.view", &[("type", "alphabeticalByName"), ("size", "500"), ("offset", &albums.len().to_string())])?;
                    let a = v["albumList2"]["album"].as_array().cloned().unwrap_or_default();
                    let n = a.len(); albums.extend(a.iter().filter_map(|x| x["id"].as_str().map(str::to_string)));
                    if n < 500 { break; }
                }
                let next = std::sync::atomic::AtomicUsize::new(0);
                let got = Mutex::new((vec![], None::<String>));
                std::thread::scope(|s| for _ in 0..5 { s.spawn(|| while let Some(id) = albums.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    if got.lock().1.is_some() { break; }
                    match self.sub_json("getAlbum.view", &[("id", id)]) { Ok(v) => { let mut g = got.lock(); g.0.push(v["album"].clone()); told(g.0.len()); } Err(e) => { got.lock().1 = Some(e); } }
                }); });
                let (al, err) = got.into_inner();
                if let Some(e) = err { return Err(e); }
                for a in &al { for x in a["song"].as_array().into_iter().flatten() {
                    let Some(id) = x["id"].as_str() else { continue };
                    let (s, n) = (|k: &str| x[k].as_str().unwrap_or("").to_string(), |k: &str| x[k].as_u64().unwrap_or(0));
                    let codec = s("suffix").to_uppercase();
                    let g = &x["replayGain"];
                    out.push((Track { title: s("title"), artist: s("artist"), album: s("album"), album_artist: a["artist"].as_str().unwrap_or("").into(), genre: s("genre"), year: n("year") as u32, track_no: n("track") as u32, disc_no: n("discNumber").max(1) as u32, secs: x["duration"].as_f64().unwrap_or(0.0), size: n("size"), rate: n("samplingRate") as u32, bits: n("bitDepth") as u32, bitrate: n("bitRate") as u32, lossy: lossy(&codec), codec, rg_track: g["trackGain"].as_f64(), rg_track_peak: g["trackPeak"].as_f64(), rg_album: g["albumGain"].as_f64(), rg_album_peak: g["albumPeak"].as_f64(), ..make(id) }, a["coverArt"].as_str().or(x["coverArt"].as_str()).unwrap_or("").to_string()));
                } }
            }
            Kind::Jellyfin => loop {
                let r = self.jf("/Items").query("userId", &self.salt).query("IncludeItemTypes", "Audio").query("Recursive", "true").query("Fields", "MediaSources,Genres").query("StartIndex", &out.len().to_string()).query("Limit", "400").call().map_err(plain)?;
                let v: Value = r.into_json().map_err(|e| e.to_string())?;
                let items = v["Items"].as_array().cloned().unwrap_or_default();
                if items.is_empty() { break; }
                for x in &items {
                    let id = x["Id"].as_str().unwrap_or("");
                    let (s, n) = (|k: &str| x[k].as_str().unwrap_or("").to_string(), |k: &str| x[k].as_u64().unwrap_or(0));
                    let m = &x["MediaSources"][0];
                    let a = m["MediaStreams"].as_array().and_then(|v| v.iter().find(|s| s["Type"] == "Audio")).cloned().unwrap_or_default();
                    let codec = a["Codec"].as_str().or(m["Container"].as_str()).unwrap_or("").to_uppercase();
                    let list = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(";")).unwrap_or_default();
                    let pic = if x["AlbumPrimaryImageTag"].is_string() { s("AlbumId") } else if x["ImageTags"]["Primary"].is_string() { id.to_string() } else { String::new() };
                    out.push((Track { title: s("Name"), artist: list(&x["Artists"]), album: s("Album"), album_artist: s("AlbumArtist"), genre: list(&x["Genres"]), year: n("ProductionYear") as u32, track_no: n("IndexNumber") as u32, disc_no: n("ParentIndexNumber").max(1) as u32, secs: x["RunTimeTicks"].as_f64().unwrap_or(0.0) / 1e7, size: m["Size"].as_u64().unwrap_or(0), rate: a["SampleRate"].as_u64().unwrap_or(0) as u32, bits: a["BitDepth"].as_u64().unwrap_or(0) as u32, channels: a["Channels"].as_u64().unwrap_or(2) as u32, bitrate: (a["BitRate"].as_u64().unwrap_or(0) / 1000) as u32, lossy: lossy(&codec), codec, ..make(id) }, pic));
                }
                told(out.len());
                if out.len() as u64 >= v["TotalRecordCount"].as_u64().unwrap_or(0) { break; }
            },
        }
        // One picture per cover, a few at a time.
        let mut pics: Vec<String> = out.iter().map(|x| x.1.clone()).filter(|x| !x.is_empty()).collect(); pics.sort(); pics.dedup();
        let known: HashMap<String, u64> = store::load("server-art.json");
        let have = Mutex::new(known);
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| for _ in 0..4 { s.spawn(|| while let Some(p) = pics.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let k = format!("{}/{p}", self.id);
            if have.lock().get(&k).is_some_and(|a| art::path(*a).is_some()) { continue; }
            let r = match self.kind { Kind::Subsonic => self.sub("getCoverArt.view", &[("id", p), ("size", "1000")]).call(), Kind::Jellyfin => self.jf(&format!("/Items/{p}/Images/Primary")).query("maxWidth", "1000").call() };
            let mut b = vec![];
            if r.ok().and_then(|r| r.into_reader().take(20 << 20).read_to_end(&mut b).ok()).is_some() { let a = art::store(&b); if a != 0 { have.lock().insert(k, a); } }
        }); });
        let have = have.into_inner();
        store::save("server-art.json", &have);
        Ok(out.into_iter().map(|(mut t, p)| {
            t.art = have.get(&format!("{}/{p}", self.id)).copied().unwrap_or(0);
            if t.artist.is_empty() { t.artist = if t.album_artist.is_empty() { "Unknown artist".into() } else { t.album_artist.clone() }; }
            if t.title.is_empty() { t.title = "Untitled".into(); } if t.album.is_empty() { t.album = t.title.clone(); }
            t
        }).collect())
    }
    fn stream(&self, id: &str) -> Result<ureq::Response, String> {
        match self.kind { Kind::Subsonic => self.sub("stream.view", &[("id", id), ("format", "raw")]).call(), Kind::Jellyfin => self.jf(&format!("/Audio/{id}/stream")).query("static", "true").call() }.map_err(plain)
    }
}

/// The original file, from the address the server keeps for downloads. It answers only accounts that may take copies.
pub(crate) fn original(url: &str) -> Result<ureq::Response, crate::download::Error> {
    use crate::download::Error;
    let (sid, id) = url.trim_start_matches("ao:net/").split_once('/').ok_or(Error::NoServer)?;
    let s = ALL.lock().iter().find(|s| s.id == sid).cloned().ok_or(Error::NoServer)?;
    let r = match s.kind { Kind::Subsonic => s.sub("download.view", &[("id", id)]).call(), Kind::Jellyfin => s.jf(&format!("/Items/{id}/Download")).call() };
    let r = match r { Ok(r) => r, Err(ureq::Error::Status(401 | 403, _)) => return Err(Error::NotAllowed), Err(e) => return Err(Error::Server(plain(e))) };
    let kind = r.content_type().to_string();
    if kind.contains("json") || kind.contains("xml") {
        // Subsonic reports trouble as a normal answer.
        let v: Value = r.into_json().unwrap_or_default();
        let e = &v["subsonic-response"]["error"];
        return Err(match (e["code"].as_i64(), e["message"].as_str()) { (Some(50), _) => Error::NotAllowed, (_, Some(m)) => Error::Server(m.into()), _ => Error::NotAudio });
    }
    if kind.starts_with("text/") { return Err(Error::NotAudio); }
    Ok(r)
}

/// A file on its way. Readers wait for the part they need.
struct Dl { path: PathBuf, have: Mutex<(u64, Option<Result<(), String>>)>, more: Condvar, total: u64 }
struct Growing { d: Arc<Dl>, f: File, at: u64 }
impl Growing {
    fn wait(&self, to: u64) -> std::io::Result<u64> {
        let mut h = self.d.have.lock();
        loop {
            if h.0 >= to { return Ok(h.0); }
            match &h.1 { Some(Ok(())) => return Ok(h.0), Some(Err(e)) => return Err(std::io::Error::other(e.clone())), None => {} }
            if self.d.more.wait_for(&mut h, Duration::from_secs(30)).timed_out() { return Err(std::io::ErrorKind::TimedOut.into()); }
        }
    }
}
impl Read for Growing { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { if self.d.total > 0 && self.at >= self.d.total { return Ok(0); } let h = self.wait(self.at + 1)?; let n = (h.saturating_sub(self.at) as usize).min(b.len()); if n == 0 { return Ok(0); } self.f.seek(SeekFrom::Start(self.at))?; let k = self.f.read(&mut b[..n])?; self.at += k as u64; Ok(k) } }
impl Seek for Growing { fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> { let t = match p { SeekFrom::Start(x) => x as i64, SeekFrom::Current(x) => self.at as i64 + x, SeekFrom::End(x) => { let n = if self.d.total > 0 { self.d.total } else { self.wait(u64::MAX)? }; n as i64 + x } }; if t < 0 { return Err(std::io::ErrorKind::InvalidInput.into()); } self.at = t as u64; Ok(self.at) } }
impl ao_engine::source::MediaSource for Growing { fn is_seekable(&self) -> bool { true } fn byte_len(&self) -> Option<u64> { (self.d.total > 0).then_some(self.d.total) } }

fn cache() -> PathBuf { let d = store::cache_dir().join("stream"); let _ = std::fs::create_dir_all(&d); d }
/// Keep the newest files up to `limit` bytes.
pub fn trim(limit: u64) {
    let mut v: Vec<(std::time::SystemTime, u64, PathBuf)> = std::fs::read_dir(cache()).into_iter().flatten().flatten().filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).filter(|x| x.2.extension().is_some_and(|e| e == "dat")).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut n = 0; for (_, s, p) in v { n += s; if n > limit { let _ = std::fs::remove_file(p); } }
}
fn fetch(url: &str) -> Result<(Option<PathBuf>, Option<Arc<Dl>>), String> {
    let mut p = url.trim_start_matches("ao:net/").splitn(2, '/');
    let (sid, id) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
    let done = cache().join(format!("{:016x}.dat", hash(url)));
    if done.exists() { return Ok((Some(done), None)); }
    static NOW: Mutex<Option<HashMap<String, Weak<Dl>>>> = Mutex::new(None);
    let mut now = NOW.lock();
    let now = now.get_or_insert_with(HashMap::new);
    if let Some(d) = now.get(url).and_then(|w| w.upgrade()) { if !matches!(d.have.lock().1, Some(Err(_))) { return Ok((None, Some(d))); } }
    let s = ALL.lock().iter().find(|s| s.id == sid).cloned().ok_or("That music server is no longer connected")?;
    let r = s.stream(id)?;
    if r.content_type().contains("json") || r.content_type().contains("xml") { return Err("The server did not send the track".into()); }
    let total = r.header("Content-Length").and_then(|x| x.parse().ok()).unwrap_or(0);
    let part = done.with_extension(format!("{}.part", random(3)));
    let mut f = File::create(&part).map_err(|e| e.to_string())?;
    let d = Arc::new(Dl { path: part.clone(), have: Mutex::new((0, None)), more: Condvar::new(), total });
    now.insert(url.into(), Arc::downgrade(&d));
    let k = d.clone();
    std::thread::spawn(move || {
        let (mut r, mut b) = (r.into_reader(), vec![0u8; 65536]);
        let end = loop {
            // Nobody is listening any more: stop pulling.
            if Arc::strong_count(&k) == 1 && k.have.lock().0 > 0 && total > 0 && k.have.lock().0 < total / 2 { break Err("Stopped".to_string()); }
            match r.read(&mut b) { Ok(0) => break if total > 0 && k.have.lock().0 < total { Err("The connection to the server was lost".into()) } else { Ok(()) }, Ok(n) => { if let Err(e) = f.write_all(&b[..n]) { break Err(e.to_string()); } k.have.lock().0 += n as u64; k.more.notify_all(); } Err(_) => break Err("The connection to the server was lost".into()) }
        };
        drop(f);
        if end.is_ok() { let _ = std::fs::hard_link(&part, &done).or_else(|_| std::fs::copy(&part, &done).map(|_| ())); }
        k.have.lock().1 = Some(end); k.more.notify_all();
    });
    Ok((None, Some(d)))
}
impl Drop for Dl { fn drop(&mut self) { let _ = std::fs::remove_file(&self.path); } }

/// Teach the engine to open `ao:net/…` addresses.
pub fn install() {
    for e in std::fs::read_dir(cache()).into_iter().flatten().flatten() { if e.path().extension().is_some_and(|x| x == "part") { let _ = std::fs::remove_file(e.path()); } }
    ao_engine::source::set_remote(Box::new(|url| {
        let (file, d) = fetch(url)?;
        let open = |p: &Path| File::open(p).map_err(|e| e.to_string());
        Ok(match (file, d) {
            (Some(p), _) => ao_engine::source::Remote { src: Box::new(open(&p)?), whole: Box::new(move || Ok(p.clone())) },
            (None, Some(d)) => { let k = d.clone(); ao_engine::source::Remote { src: Box::new(Growing { f: open(&d.path)?, d, at: 0 }), whole: Box::new(move || { let mut h = k.have.lock(); while h.1.is_none() { k.more.wait(&mut h); } h.1.clone().unwrap().map(|_| k.path.clone()) }) } }
            _ => return Err("Nothing to play".into()),
        })
    }));
}
