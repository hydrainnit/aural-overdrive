//! Keeping music from the listener's own server on this computer.
//!
//! Each file comes from the server's own download address, so the server decides who may take a copy.
//! It arrives under a temporary name on the same disk, and only takes its real name once every byte is there.
use crate::{random, servers};
use ao_library::{store, Track, TrackId};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, fmt, fs::{self, File}, io::{self, Read, Write}, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, AtomicU64, Ordering::*}, Arc}, time::{Duration, SystemTime}};

#[derive(Clone, Debug, PartialEq)]
pub enum Error { Stopped, NotAllowed, NoServer, NotAudio, TooLarge { size: u64, limit: u64 }, Incomplete { got: u64, want: u64 }, DiskFull, Disk(String), Server(String) }
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Stopped => f.write_str("Stopped"),
            Error::NotAllowed => f.write_str("Your server does not allow this account to download"),
            Error::NoServer => f.write_str("That music server is no longer connected"),
            Error::NotAudio => f.write_str("The server sent something that is not music"),
            Error::TooLarge { size, limit } => write!(f, "Larger than your limit ({} of {})", bytes(*size), bytes(*limit)),
            Error::Incomplete { got, want } => write!(f, "The connection was lost at {} of {}", bytes(*got), bytes(*want)),
            Error::DiskFull => f.write_str("There is not enough space on the disk"),
            Error::Disk(e) => write!(f, "Could not write the file: {e}"),
            Error::Server(e) => f.write_str(e),
        }
    }
}
impl From<io::Error> for Error { fn from(e: io::Error) -> Self { if e.kind() == io::ErrorKind::StorageFull { Error::DiskFull } else { Error::Disk(e.to_string()) } } }
pub fn bytes(n: u64) -> String { let m = n as f64 / 1e6; if m >= 1000.0 { format!("{:.1} GB", m / 1000.0) } else if m >= 10.0 { format!("{m:.0} MB") } else { format!("{m:.1} MB") } }

// ---- what is already here

/// Size and time are kept so that a file changed since is never mistaken for ours when removing.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Kept { path: PathBuf, size: u64, mtime: u64 }
static KEPT: Mutex<Option<HashMap<String, Kept>>> = Mutex::new(None);
fn index() -> PathBuf { store::root_dir().join("downloads.json") }
fn kept<R>(f: impl FnOnce(&mut HashMap<String, Kept>) -> R) -> R {
    let mut g = KEPT.lock();
    f(g.get_or_insert_with(|| fs::read(index()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
}
fn stamp(p: &Path) -> io::Result<(u64, u64)> { let m = fs::metadata(p)?; Ok((m.len(), m.modified()?.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))) }
fn key(p: &Path) -> &str { p.to_str().unwrap_or("") }

/// The copy on this computer of a server track, if there is one.
pub fn local(track: &Path) -> Option<PathBuf> { let k = key(track); if !k.starts_with("ao:net/") { return None; } kept(|m| m.get(k).map(|k| k.path.clone())).filter(|p| p.is_file()) }
/// Every server track with a copy here, for drawing lists without asking the disk about each row.
pub fn all() -> HashSet<String> { let v: Vec<(String, PathBuf)> = kept(|m| m.iter().map(|(k, v)| (k.clone(), v.path.clone())).collect()); v.into_iter().filter(|x| x.1.is_file()).map(|x| x.0).collect() }
/// Delete the copy AO made. A file that was changed afterwards is the listener's own and stays.
pub fn remove(track: &Path) -> Result<(), String> {
    let Some(k) = kept(|m| m.get(key(track)).cloned()) else { return Ok(()) };
    if let Ok(now) = stamp(&k.path) {
        if now != (k.size, k.mtime) { return Err("That file was changed after it was downloaded, so AO left it alone".into()); }
        fs::remove_file(&k.path).map_err(|e| e.to_string())?;
        // Only ever removes folders that are empty.
        if let Some(d) = k.path.parent() { if fs::remove_dir(d).is_ok() { if let Some(d) = d.parent() { let _ = fs::remove_dir(d); } } }
    }
    kept(|m| { m.remove(key(track)); store::save_to(&index(), m); });
    Ok(())
}
/// Drop scanned files that are copies of a server track in the same list, so nothing shows twice.
pub fn once(t: Vec<Track>) -> Vec<Track> {
    let here: HashSet<String> = t.iter().filter(|t| t.remote()).map(|t| key(&t.path).to_string()).collect();
    if here.is_empty() { return t; }
    let twins: HashSet<PathBuf> = kept(|m| m.iter().filter(|(k, _)| here.contains(*k)).map(|(_, v)| v.path.clone()).collect());
    t.into_iter().filter(|t| !twins.contains(&t.path)).collect()
}
/// Copies whose server track is not in the list any more: they need their folder in the library to be seen.
pub fn orphans(t: &[Track]) -> bool { let here: HashSet<&str> = t.iter().map(|t| key(&t.path)).collect(); let v: Vec<PathBuf> = kept(|m| m.iter().filter(|(k, _)| !here.contains(k.as_str())).map(|(_, v)| v.path.clone()).collect()); v.iter().any(|p| p.is_file()) }

// ---- names

/// One folder or file name that Windows, macOS and Linux all accept, and that can never lead anywhere else.
pub fn clean(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c }).collect();
    let mut t = t.split_whitespace().collect::<Vec<_>>().join(" ").trim_start_matches(['.', ' ']).to_string();
    let mut n = t.len().min(120); while !t.is_char_boundary(n) { n -= 1; } t.truncate(n);
    let t = t.trim_end_matches(['.', ' ']);
    if t.is_empty() { return "Unknown".into(); }
    let stem = t.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let port = stem.strip_prefix("COM").or(stem.strip_prefix("LPT")).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    if port || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") { format!("_{t}") } else { t.into() }
}
/// Artist, album, then "03 Title".
fn place(t: &Track, ext: &str) -> (PathBuf, String) {
    let who = if t.album_artist.trim().is_empty() { ao_library::primary_artist(&t.artist) } else { t.album_artist.clone() };
    let no = match (t.disc_no, t.track_no) { (_, 0) => String::new(), (d, n) if d > 1 => format!("{d}-{n:02} "), (_, n) => format!("{n:02} ") };
    (PathBuf::from(clean(&who)).join(clean(&t.album)), format!("{}.{ext}", clean(&format!("{no}{}", t.title))))
}
fn music(e: &str) -> Option<String> { let e = e.to_ascii_lowercase(); ao_engine::source::EXTENSIONS.contains(&e.as_str()).then_some(e) }
/// The server's own file name knows best, then the declared type, then what the library says.
fn extension(r: &ureq::Response, t: &Track) -> Option<String> {
    let named = r.header("Content-Disposition").and_then(|d| d.rsplit('.').next()).map(|e| e.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>()).and_then(|e| music(&e));
    named.or_else(|| Some(match r.content_type() { "audio/flac" | "audio/x-flac" => "flac", "audio/mpeg" | "audio/mp3" => "mp3", "audio/mp4" | "audio/m4a" | "audio/x-m4a" => "m4a", "audio/wav" | "audio/x-wav" | "audio/wave" => "wav", "audio/aiff" | "audio/x-aiff" => "aiff", "audio/ogg" => "ogg", "audio/opus" => "opus", "audio/aac" => "aac", _ => return None }.to_string()))
        .or_else(|| match t.codec.as_str() { "VORBIS" => Some("ogg".into()), "ALAC" => Some("m4a".into()), "WAVPACK" => Some("wv".into()), c => music(c) })
}

// ---- one file

/// Where files wait until they are complete. On the same disk as their destination, so taking the real name is one step.
fn waiting(folder: &Path) -> PathBuf { folder.join(".ao-downloading") }
/// Removes the unfinished file however the download ends.
struct Part(PathBuf);
/// Held while the waiting folder is made or cleared away, so that one download never removes it under another.
static TIDY: Mutex<()> = Mutex::new(());
impl Drop for Part { fn drop(&mut self) { let _one = TIDY.lock(); let _ = fs::remove_file(&self.0); if let Some(d) = self.0.parent() { let _ = fs::remove_dir(d); } } }
/// Leftovers from a crash or a power cut.
pub fn sweep(folder: &Path) {
    for e in fs::read_dir(waiting(folder)).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > Duration::from_secs(3600));
        if old && e.path().extension().is_some_and(|x| x == "part") { let _ = fs::remove_file(e.path()); }
    }
    let _one = TIDY.lock(); let _ = fs::remove_dir(waiting(folder));
}
/// Give a finished file its real name without ever replacing another.
fn settle(part: &Path, dir: &Path, name: &str) -> Result<PathBuf, Error> {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    for n in 1..1000 {
        let to = dir.join(if n == 1 { name.to_string() } else { format!("{stem} ({n}).{ext}") });
        match fs::hard_link(part, &to) {
            Ok(()) => return Ok(to),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            // Disks without links, such as exFAT: hold the name first, then move onto it.
            Err(_) => match File::options().write(true).create_new(true).open(&to) {
                Ok(f) => { drop(f); return match fs::rename(part, &to) { Ok(()) => Ok(to), Err(e) => { let _ = fs::remove_file(&to); Err(e.into()) } }; }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            },
        }
    }
    Err(Error::Disk("too many files with that name".into()))
}
#[derive(Default)]
pub struct Meter { pub got: AtomicU64, pub total: AtomicU64, pub stop: AtomicBool }
/// Fetch one track into `folder`. `limit` is in bytes, 0 for none.
pub fn save(t: &Track, folder: &Path, limit: u64, m: &Meter) -> Result<PathBuf, Error> {
    if let Some(p) = local(&t.path) { return Ok(p); }
    let over = |size: u64| if limit > 0 && size > limit { Err(Error::TooLarge { size, limit }) } else { Ok(()) };
    over(t.size)?;
    let r = servers::original(key(&t.path))?;
    let ext = extension(&r, t).ok_or(Error::NotAudio)?;
    let sent: Option<u64> = r.header("Content-Length").and_then(|x| x.parse().ok());
    // Without a length from the server, the size it listed is the only way to tell a whole file from half of one.
    let want = sent.unwrap_or(t.size);
    over(want)?;
    m.got.store(0, Relaxed); m.total.store(want, Relaxed);
    let wait = waiting(folder);
    let part = Part(wait.join(format!("{}.part", random(8))));
    let mut f = { let _one = TIDY.lock(); fs::create_dir_all(&wait)?; File::options().write(true).create_new(true).open(&part.0)? };
    let (mut r, mut b, mut got) = (r.into_reader(), vec![0u8; 128 << 10], 0u64);
    loop {
        if m.stop.load(Relaxed) { return Err(Error::Stopped); }
        let n = match r.read(&mut b) { Ok(n) => n, Err(e) if e.kind() == io::ErrorKind::Interrupted => continue, Err(_) => return Err(Error::Incomplete { got, want }) };
        if n == 0 { break; }
        got += n as u64;
        over(got)?;
        f.write_all(&b[..n])?;
        m.got.store(got, Relaxed);
    }
    if got == 0 || (want > 0 && got != want) { return Err(Error::Incomplete { got, want }); }
    f.sync_all()?;
    drop(f);
    if m.stop.load(Relaxed) { return Err(Error::Stopped); }
    let (dir, name) = place(t, &ext);
    let dir = folder.join(dir);
    fs::create_dir_all(&dir)?;
    let to = settle(&part.0, &dir, &name)?;
    let (size, mtime) = stamp(&to)?;
    kept(|m| { m.insert(key(&t.path).into(), Kept { path: to.clone(), size, mtime }); store::save_to(&index(), m); });
    Ok(to)
}

// ---- many files

#[derive(Clone, Debug, PartialEq)]
pub enum State { Waiting, Going, Done, Failed(Error) }
pub struct Item { pub track: Track, pub meter: Meter, state: Mutex<State> }
impl Item {
    pub fn state(&self) -> State { self.state.lock().clone() }
    pub fn part(&self) -> f32 { let t = self.meter.total.load(Relaxed); if t == 0 { 0.0 } else { (self.meter.got.load(Relaxed) as f32 / t as f32).min(1.0) } }
}
#[derive(Clone)]
pub struct Rules { pub folder: PathBuf, pub limit: u64 }
struct Inner { items: Vec<Arc<Item>>, rules: Rules, workers: usize }
/// Two files at a time: kind to a small home server, and playback always has room.
const AT_ONCE: usize = 2;
#[derive(Clone)]
pub struct Queue(Arc<Mutex<Inner>>);
impl Queue {
    pub fn new(rules: Rules) -> Queue { Queue(Arc::new(Mutex::new(Inner { items: vec![], rules, workers: 0 }))) }
    pub fn rules(&self, r: Rules) { self.0.lock().rules = r; }
    pub fn items(&self) -> Vec<Arc<Item>> { self.0.lock().items.clone() }
    pub fn busy(&self) -> bool { self.0.lock().workers > 0 }
    /// Add tracks that are not here or on their way already; returns how many. `told` hears about each one that ends.
    pub fn add(&self, tracks: impl IntoIterator<Item = Track>, told: impl Fn(TrackId, State) + Send + Clone + 'static) -> usize {
        let have = all();
        let mut g = self.0.lock();
        let mut n = 0;
        for t in tracks {
            if !key(&t.path).starts_with("ao:net/") || have.contains(key(&t.path)) { continue; }
            if g.items.iter().any(|i| i.track.id == t.id && matches!(i.state(), State::Waiting | State::Going)) { continue; }
            g.items.retain(|i| i.track.id != t.id);
            g.items.push(Arc::new(Item { track: t, meter: Default::default(), state: Mutex::new(State::Waiting) }));
            n += 1;
        }
        while g.workers < AT_ONCE.min(g.items.iter().filter(|i| i.state() == State::Waiting).count()) {
            g.workers += 1;
            let (q, told) = (self.clone(), told.clone());
            std::thread::spawn(move || q.work(told));
        }
        n
    }
    fn work(&self, told: impl Fn(TrackId, State)) {
        loop {
            let (i, r) = {
                let mut g = self.0.lock();
                let Some(i) = g.items.iter().find(|i| i.state() == State::Waiting).cloned() else { g.workers -= 1; return };
                *i.state.lock() = State::Going;
                (i, g.rules.clone())
            };
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| save(&i.track, &r.folder, r.limit, &i.meter))).unwrap_or(Err(Error::NotAudio));
            let end = match end { Ok(_) => State::Done, Err(e) => State::Failed(e) };
            // A full disk or a missing permission will not get better by asking again for the rest.
            if matches!(end, State::Failed(Error::DiskFull | Error::NotAllowed)) { for x in self.items() { let mut s = x.state.lock(); if *s == State::Waiting { *s = end.clone(); } } }
            *i.state.lock() = end.clone();
            told(i.track.id, end);
        }
    }
    pub fn stop(&self) { for i in self.items() { i.meter.stop.store(true, Relaxed); let mut s = i.state.lock(); if *s == State::Waiting { *s = State::Failed(Error::Stopped); } } }
    /// Forget everything that has ended.
    pub fn clear(&self) { self.0.lock().items.retain(|i| matches!(i.state(), State::Waiting | State::Going)); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{BufRead, BufReader}, net::TcpListener, sync::atomic::AtomicUsize};

    /// A stand-in music server. The track id decides how it behaves.
    fn serve() -> (String, Arc<AtomicUsize>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, live) = (format!("http://{}", l.local_addr().unwrap()), Arc::new(AtomicUsize::new(0)));
        let most = Arc::new(AtomicUsize::new(0)); let top = most.clone();
        std::thread::spawn(move || for c in l.incoming().flatten() { let (live, top) = (live.clone(), top.clone()); std::thread::spawn(move || {
            let mut line = String::new(); let mut r = BufReader::new(c.try_clone().unwrap()); r.read_line(&mut line).unwrap();
            let mut auth = false;
            loop { let mut h = String::new(); if r.read_line(&mut h).unwrap_or(0) < 3 { break; } auth |= h.to_ascii_lowercase().starts_with("authorization:") && h.contains("tok"); }
            let mut c = c; let ok = line.contains("/rest/download.view") && line.contains("u=me") && line.contains("t=tok") || line.contains("/Items/") && line.contains("/Download ") && auth;
            let id = line.split("id=").nth(1).or(line.split("/Items/").nth(1)).unwrap_or("").split(['&', ' ', '/']).next().unwrap().to_string();
            let body = vec![7u8; 300_000];
            let head = |n: usize, k: &str| format!("HTTP/1.1 200 OK\r\nContent-Type: {k}\r\nContent-Length: {n}\r\nContent-Disposition: attachment; filename=\"a.b.flac\"\r\nConnection: close\r\n\r\n");
            if !ok { let _ = c.write_all(b"HTTP/1.1 404 No\r\nContent-Length: 0\r\n\r\n"); return; }
            top.fetch_max(live.fetch_add(1, SeqCst) + 1, SeqCst);
            let _ = match id.as_str() {
                "refused" => { let j = r#"{"subsonic-response":{"status":"failed","error":{"code":50,"message":"no"}}}"#; c.write_all((head(j.len(), "application/json") + j).as_bytes()) }
                "forbidden" => c.write_all(b"HTTP/1.1 403 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                "page" => c.write_all((head(4, "text/html") + "<ht>").as_bytes()),
                "cut" => c.write_all(head(300_000, "audio/flac").as_bytes()).and_then(|_| c.write_all(&body[..90_000])),
                "nolen" => c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/flac\r\nConnection: close\r\n\r\n").and_then(|_| c.write_all(&body[..90_000])),
                "slow" => c.write_all(head(300_000, "audio/flac").as_bytes()).and_then(|_| { for x in body.chunks(3000) { c.write_all(x)?; std::thread::sleep(Duration::from_millis(20)); } Ok(()) }),
                _ => c.write_all(head(300_000, "audio/flac").as_bytes()).and_then(|_| { std::thread::sleep(Duration::from_millis(30)); c.write_all(&body) }),
            };
            live.fetch_sub(1, SeqCst);
        }); });
        (at, most)
    }
    fn track(server: &str, id: &str, title: &str) -> Track { Track { id: ao_library::hash(&format!("{server}{id}")), path: format!("ao:net/{server}/{id}").into(), title: title.into(), artist: "AC/DC; Guest".into(), album: "../../up".into(), track_no: 3, disc_no: 1, size: 300_000, codec: "FLAC".into(), ..Default::default() } }
    fn files(d: &Path) -> Vec<PathBuf> { let mut v = vec![]; for e in fs::read_dir(d).into_iter().flatten().flatten() { if e.path().is_dir() { v.extend(files(&e.path())); } else { v.push(e.path()); } } v.sort(); v }

    #[test]
    fn names_are_safe_everywhere() {
        for (a, b) in [("../../etc", "etc"), ("AC/DC", "AC DC"), ("a:b*c?", "a b c"), ("...", "Unknown"), ("", "Unknown"), ("CON", "_CON"), ("com1.x", "_com1.x"), ("Comet", "Comet"), ("end. ", "end"), ("ध्वनि", "ध्वनि")] { assert_eq!(clean(a), b); }
        assert!(clean(&"தமிழ்".repeat(90)).len() <= 120);
    }
    #[test]
    fn downloads_are_whole_or_absent() {
        let home = std::env::temp_dir().join(format!("ao-dl-{}", random(6)));
        std::env::set_var("AO_HOME", &home);
        let (url, most) = serve();
        let sub = servers::Server { id: "s1".into(), url: url.clone(), user: "me".into(), token: "tok".into(), salt: "x".into(), on: true, ..Default::default() };
        servers::save(&[sub.clone(), servers::Server { id: "j1".into(), kind: servers::Kind::Jellyfin, ..sub }]);
        let d = home.join("music");
        let get = |s: &str, id: &str, limit| save(&track(s, id, "So: it?"), &d, limit, &Meter::default());
        // Whole files, from both kinds of server, that never replace each other or leave the folder.
        let a = get("s1", "one", 0).unwrap();
        assert_eq!(a, d.join("AC DC").join("up").join("03 So it.flac"));
        assert_eq!(fs::metadata(&a).unwrap().len(), 300_000);
        assert_eq!(get("j1", "two", 0).unwrap(), d.join("AC DC").join("up").join("03 So it (2).flac"));
        assert_eq!(get("s1", "one", 0).unwrap(), a, "a second request reuses the copy");
        // Everything that goes wrong has its own error and leaves nothing behind.
        assert_eq!(get("s1", "refused", 0), Err(Error::NotAllowed));
        assert_eq!(get("j1", "forbidden", 0), Err(Error::NotAllowed));
        assert_eq!(get("s1", "page", 0), Err(Error::NotAudio));
        assert_eq!(get("s1", "cut", 0), Err(Error::Incomplete { got: 90_000, want: 300_000 }));
        assert_eq!(get("s1", "nolen", 0), Err(Error::Incomplete { got: 90_000, want: 300_000 }));
        assert_eq!(get("s1", "big", 1000), Err(Error::TooLarge { size: 300_000, limit: 1000 }));
        assert_eq!(get("gone", "x", 0), Err(Error::NoServer));
        assert_eq!(files(&d).len(), 2);
        assert!(!waiting(&d).exists());
        // A server track and its copy are one entry; without the server the copy stands alone.
        let copy = Track { path: a.clone(), ..Default::default() };
        assert_eq!(once(vec![copy.clone(), track("s1", "one", "")]).len(), 1);
        assert_eq!(once(vec![copy.clone(), track("s1", "other", "")]).len(), 2);
        assert!(orphans(&[copy]) && !orphans(&[track("s1", "one", ""), track("j1", "two", "")]));
        // Removing touches only what AO wrote and nobody changed.
        fs::write(d.join("AC DC/up/03 So it (2).flac"), b"mine now").unwrap();
        assert!(remove(&track("j1", "two", "").path).is_err());
        remove(&track("s1", "one", "").path).unwrap();
        assert!(!a.exists() && files(&d).len() == 1);
        // A queue: two at a time, stoppable, and the stopped one leaves no trace.
        let q = Queue::new(Rules { folder: d.clone(), limit: 0 });
        most.store(0, SeqCst);
        assert_eq!(q.add((0..6).map(|i| track("s1", &format!("q{i}"), &format!("Q{i}"))), |_, _| {}), 6);
        while q.busy() { std::thread::sleep(Duration::from_millis(5)); }
        assert_eq!((q.items().iter().map(|i| i.state()).filter(|s| *s != State::Done).collect::<Vec<_>>(), files(&d).len()), (vec![], 7), "{:?}", files(&d));
        assert_eq!(most.load(SeqCst), 2);
        q.clear(); assert!(q.items().is_empty());
        q.add([track("s1", "slow", "Slow"), track("s1", "slow", "Slow")], |_, _| {});
        while q.items()[0].part() == 0.0 { std::thread::sleep(Duration::from_millis(5)); }
        assert_eq!(q.items().len(), 1);
        q.stop();
        while q.busy() { std::thread::sleep(Duration::from_millis(5)); }
        assert_eq!(q.items()[0].state(), State::Failed(Error::Stopped));
        assert!(files(&d).len() == 7 && !waiting(&d).exists());
        fs::remove_dir_all(&home).unwrap();
    }
}
