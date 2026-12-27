//! Control AO from a phone on the same network. AO serves one small page; a six-digit code pairs a device.
use crate::browse::{self, Lists};
use ao_library::{art, Library, TrackId};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::{io::{BufRead, BufReader, Read, Write}, net::{IpAddr, TcpListener, TcpStream, UdpSocket}, sync::{atomic::{AtomicBool, Ordering::*}, Arc}, time::{Duration, Instant}};

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd { Toggle, Next, Prev, Seek(f64), Volume(f32), Play(u64), PlayNext(u64), Jump(usize), /** a whole list, from one of its songs */ Open(Vec<TrackId>, usize, bool), Like, Shuffle, Repeat }
pub struct Shared { pub state: Mutex<Value>, pub lib: Mutex<Arc<Library>>, pub lists: Mutex<Lists>, pub pin: String, tokens: Mutex<Vec<String>>, wrong: Mutex<(u32, Option<Instant>)> }
pub struct Remote { pub sh: Arc<Shared>, pub port: u16, run: Arc<AtomicBool> }

/// This computer's address on the local network. Nothing is sent: connecting a UDP socket only picks a route.
pub fn address() -> Option<IpAddr> { let s = UdpSocket::bind("0.0.0.0:0").ok()?; s.connect("192.0.2.1:9").ok()?; s.local_addr().ok().map(|a| a.ip()).filter(|i| !i.is_loopback() && !i.is_unspecified()) }

impl Remote {
    pub fn start(lib: Arc<Library>, tx: impl Fn(Cmd) + Send + Sync + 'static) -> Result<Remote, String> {
        let l = (47800..47820).find_map(|p| TcpListener::bind(("0.0.0.0", p)).ok()).ok_or("No free network port")?;
        let port = l.local_addr().map_err(|e| e.to_string())?.port();
        let n = u32::from_str_radix(&crate::random(4), 16).unwrap_or(0) % 1_000_000;
        let sh = Arc::new(Shared { state: Mutex::new(json!({})), lib: Mutex::new(lib), lists: Mutex::default(), pin: format!("{n:06}"), tokens: Mutex::default(), wrong: Mutex::default() });
        let run = Arc::new(AtomicBool::new(true));
        let (s, r, tx) = (sh.clone(), run.clone(), Arc::new(tx));
        l.set_nonblocking(true).map_err(|e| e.to_string())?;
        std::thread::Builder::new().name("ao-remote".into()).spawn(move || {
            let busy = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            // Quick to answer while a phone is in use, drowsy otherwise.
            let mut used: Option<Instant> = None;
            while r.load(Relaxed) { match l.accept() {
                Ok((c, _)) if busy.load(Relaxed) < 24 => { used = Some(Instant::now()); let (s, tx, busy) = (s.clone(), tx.clone(), busy.clone()); busy.fetch_add(1, Relaxed); std::thread::spawn(move || { let _ = c.set_nonblocking(false); let _ = serve(c, &s, &*tx); busy.fetch_sub(1, Relaxed); }); }
                Ok(_) => {} Err(_) => std::thread::sleep(Duration::from_millis(if used.is_some_and(|t| t.elapsed().as_secs() < 4) { 4 } else { 40 })),
            } }
        }).map_err(|e| e.to_string())?;
        Ok(Remote { sh, port, run })
    }
    pub fn url(&self) -> String { format!("http://{}:{}", address().map(|a| a.to_string()).unwrap_or("127.0.0.1".into()), self.port) }
    pub fn paired(&self) -> usize { self.sh.tokens.lock().len() }
    pub fn forget(&self) { self.sh.tokens.lock().clear(); }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn ask(port: u16, req: &str) -> String { let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap(); c.write_all(req.as_bytes()).unwrap(); let mut s = String::new(); let _ = c.read_to_string(&mut s); s }
    #[test]
    fn pairing_is_required_and_commands_arrive() {
        let got = Arc::new(Mutex::new(vec![])); let g = got.clone();
        let r = Remote::start(Default::default(), move |c| g.lock().push(c)).unwrap();
        let post = |p: &str, h: &str, b: &str| ask(r.port, &format!("POST {p} HTTP/1.1\r\nHost: 127.0.0.1\r\n{h}Content-Length: {}\r\n\r\n{b}", b.len()));
        assert!(ask(r.port, "GET / HTTP/1.1\r\nHost: 127.0.0.1:1\r\n\r\n").contains("Pair this device"));
        assert!(ask(r.port, "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n").starts_with("HTTP/1.1 403"));
        assert!(post("/cmd", "", "{\"c\":\"next\"}").starts_with("HTTP/1.1 401"));
        assert!(post("/pair", "", "{\"pin\":\"x\"}").starts_with("HTTP/1.1 401"));
        let a = post("/pair", "", &format!("{{\"pin\":\"{}\"}}", r.sh.pin));
        let k = a.split("\"key\":\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        assert!(post("/cmd", &format!("Cookie: ao={k}\r\n"), "{\"c\":\"next\"}").starts_with("HTTP/1.1 401"));
        for b in ["{\"c\":\"next\"}", "{\"c\":\"seek\",\"v\":12.5}", "{\"c\":\"play\",\"v\":\"18446744073709551615\"}"] { assert!(post("/cmd", &format!("X-AO-Key: {k}\r\n"), b).starts_with("HTTP/1.1 200")); }
        assert_eq!(*got.lock(), [Cmd::Next, Cmd::Seek(12.5), Cmd::Play(u64::MAX)]);
        for _ in 0..5 { post("/pair", "", "{}"); }
        assert!(post("/pair", "", &format!("{{\"pin\":\"{}\"}}", r.sh.pin)).starts_with("HTTP/1.1 429"));
    }
}
impl Drop for Remote { fn drop(&mut self) { self.run.store(false, Relaxed); } }

const KEEP: &str = "Cache-Control: max-age=604800\r\n";
fn reply(c: &mut TcpStream, code: &str, kind: &str, extra: &str, body: &[u8]) -> std::io::Result<()> {
    write!(c, "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self'\r\n{extra}\r\n", body.len())?;
    c.write_all(body)
}
fn serve(mut c: TcpStream, sh: &Shared, tx: &dyn Fn(Cmd)) -> std::io::Result<()> {
    c.set_read_timeout(Some(Duration::from_secs(5)))?; c.set_write_timeout(Some(Duration::from_secs(8)))?;
    let mut r = BufReader::new(c.try_clone()?.take(32 << 10));
    let mut line = String::new(); r.read_line(&mut line)?;
    let mut p = line.split_whitespace();
    let (method, path) = (p.next().unwrap_or("").to_string(), p.next().unwrap_or("/").to_string());
    let mut by_header = false;
    let (mut len, mut key, mut host) = (0usize, String::new(), String::new());
    loop { let mut h = String::new(); if r.read_line(&mut h)? == 0 || h.trim().is_empty() { break; } if let Some((k, v)) = h.split_once(':') { match k.to_lowercase().as_str() { "content-length" => len = v.trim().parse().unwrap_or(0), "x-ao-key" if !v.trim().is_empty() => { key = v.trim().into(); by_header = true; }, "cookie" => if key.is_empty() { key = v.split(';').find_map(|x| x.trim().strip_prefix("ao=")).unwrap_or("").into() }, "host" => host = v.trim().into(), _ => {} } } }
    // Only plain addresses: a web page elsewhere cannot reach in through a name that points here.
    let h = host.rsplit_once(':').map(|x| x.0).unwrap_or(&host);
    if h != "localhost" && h.trim_matches(['[', ']']).parse::<IpAddr>().is_err() { return reply(&mut c, "403 Forbidden", "text/plain", "", b"Use the address shown in AO"); }
    let mut body = vec![0u8; len.min(4096)]; r.read_exact(&mut body)?;
    let json = |c: &mut TcpStream, v: Value| reply(c, "200 OK", "application/json", "Cache-Control: no-store\r\n", v.to_string().as_bytes());
    let (route, query) = path.split_once('?').unwrap_or((&path, ""));
    let arg = |k: &str| -> String {
        let q = query.split('&').find_map(|x| x.strip_prefix(k)?.strip_prefix('=')).unwrap_or("").replace('+', " ");
        let b = q.as_bytes(); let (mut o, mut i) = (vec![], 0);
        while i < b.len() { if b[i] == b'%' { if let Some(v) = q.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(v); i += 3; continue; } } o.push(b[i]); i += 1; }
        String::from_utf8_lossy(&o).into_owned()
    };
    match (method.as_str(), route) {
        ("GET", "/") => return reply(&mut c, "200 OK", "text/html; charset=utf-8", "", include_str!("remote.html").as_bytes()),
        ("GET", "/logo.svg") => return reply(&mut c, "200 OK", "image/svg+xml", KEEP, include_bytes!("../../../assets/brand/ao-symbol-color.svg")),
        ("GET", p) if p.starts_with("/font/") => {
            let f: &[u8] = match &p[6..] { "expanded" => include_bytes!("../../../assets/fonts/AOExpanded.ttf"), "condensed" => include_bytes!("../../../assets/fonts/AOCondensed.ttf"), "text" => include_bytes!("../../../assets/fonts/AOText.ttf"), "semi" => include_bytes!("../../../assets/fonts/AOTextSemi.ttf"), _ => return reply(&mut c, "404 Not Found", "text/plain", "", b"") };
            return reply(&mut c, "200 OK", "font/ttf", KEEP, f);
        }
        ("POST", "/pair") => {
            let v: Value = serde_json::from_slice(&body).unwrap_or_default();
            let mut w = sh.wrong.lock();
            if w.0 >= 5 && w.1.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) { return reply(&mut c, "429 Too Many Requests", "text/plain", "", b"Too many tries. Wait a minute."); }
            if v["pin"].as_str().map(str::trim) != Some(&sh.pin) { if w.0 >= 5 { w.0 = 0; } w.0 += 1; w.1 = Some(Instant::now()); drop(w); std::thread::sleep(Duration::from_millis(300)); return reply(&mut c, "401 Unauthorized", "text/plain", "", b"That is not the code"); }
            *w = (0, None);
            let t = crate::random(24); let mut a = sh.tokens.lock(); a.push(t.clone()); if a.len() > 12 { a.remove(0); }
            return reply(&mut c, "200 OK", "application/json", &format!("Set-Cookie: ao={t}; Path=/; SameSite=Strict; HttpOnly; Max-Age=2592000\r\n"), json!({ "key": t }).to_string().as_bytes());
        }
        _ => {}
    }
    if key.is_empty() || !sh.tokens.lock().iter().any(|t| *t == key) { return reply(&mut c, "401 Unauthorized", "text/plain", "", b"Pair this device first"); }
    match (method.as_str(), route) {
        ("GET", "/state") => { let v = sh.state.lock().clone(); json(&mut c, v) }
        ("GET", p) if p.starts_with("/art/") => match u64::from_str_radix(&p[5..], 16).ok().and_then(|k| art::jpeg(k, query == "small")) { Some(b) => reply(&mut c, "200 OK", "image/jpeg", "Cache-Control: max-age=86400\r\n", &b), None => reply(&mut c, "404 Not Found", "text/plain", "", b"") },
        ("GET", "/search") => { let lib = sh.lib.lock().clone(); json(&mut c, browse::find(&lib, &arg("q"))) }
        ("GET", "/browse") => { let (lib, l) = (sh.lib.lock().clone(), sh.lists.lock().clone()); json(&mut c, browse::page(&lib, &l, &arg("k"), arg("from").parse().unwrap_or(0))) }
        ("GET", "/open") => { let (lib, l) = (sh.lib.lock().clone(), sh.lists.lock().clone()); match browse::open(&lib, &l, &arg("k"), arg("id").parse().unwrap_or(0)) { Some(v) => json(&mut c, v), None => reply(&mut c, "404 Not Found", "text/plain", "", b"") } }
        ("POST", "/cmd") if !by_header => reply(&mut c, "401 Unauthorized", "text/plain", "", b""),
        ("POST", "/cmd") => {
            let v: Value = serde_json::from_slice(&body).unwrap_or_default();
            let n = v["v"].as_f64().filter(|x| x.is_finite());
            let id = v["v"].as_str().and_then(|s| s.parse::<u64>().ok());
            let cmd = match v["c"].as_str().unwrap_or("") { "toggle" => Some(Cmd::Toggle), "next" => Some(Cmd::Next), "prev" => Some(Cmd::Prev), "like" => Some(Cmd::Like), "shuffle" => Some(Cmd::Shuffle), "repeat" => Some(Cmd::Repeat), "seek" => n.map(|x| Cmd::Seek(x.max(0.0))), "volume" => n.map(|x| Cmd::Volume(x.clamp(0.0, 1.0) as f32)), "play" => id.map(Cmd::Play), "after" => id.map(Cmd::PlayNext), "open" => {
                let (lib, l) = (sh.lib.lock().clone(), sh.lists.lock().clone());
                // The song names the place; the number only settles repeats, as the list may have changed since.
                let song = v["t"].as_str().and_then(|s| s.parse::<u64>().ok()); let at = v["at"].as_u64().unwrap_or(0) as usize;
                browse::tracks(&lib, &l, v["k"].as_str().unwrap_or(""), id.unwrap_or(0)).filter(|t| !t.is_empty()).map(|t| { let at = match song { Some(s) if t.get(at) != Some(&s) => t.iter().position(|x| *x == s).unwrap_or(0), _ => at.min(t.len() - 1) }; Cmd::Open(t, at, v["shuffle"].as_bool().unwrap_or(false)) })
            } "jump" => n.map(|x| Cmd::Jump(x.max(0.0) as usize)), _ => None };
            match cmd { Some(x) => { tx(x); json(&mut c, json!({ "ok": true })) } None => reply(&mut c, "400 Bad Request", "text/plain", "", b"") }
        }
        _ => reply(&mut c, "404 Not Found", "text/plain", "", b""),
    }
}
