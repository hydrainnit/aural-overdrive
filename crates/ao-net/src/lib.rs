//! Everything that talks to the outside: scrobbling, Discord, music servers, the phone remote and updates.
//! Nothing here runs until the listener turns it on.
pub mod discord;
pub mod download;
pub mod browse;
pub mod remote;
pub mod scrobble;
pub mod servers;
pub mod update;

pub fn agent(secs: u64) -> ureq::Agent {
    let b = ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(8)).timeout_read(std::time::Duration::from_secs(secs)).user_agent("AuralOverdrive/1.0");
    match native_tls::TlsConnector::new() { Ok(t) => b.tls_connector(std::sync::Arc::new(t)).build(), Err(_) => b.build() }
}
/// A short sentence for people instead of a library error.
pub fn plain(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(401 | 403, _) => "The sign-in was refused".into(),
        ureq::Error::Status(404, _) => "Not found at that address".into(),
        ureq::Error::Status(c, _) => format!("The server answered with error {c}"),
        ureq::Error::Transport(t) => match t.kind() { ureq::ErrorKind::Dns => "No internet connection, or the address does not exist".into(), ureq::ErrorKind::ConnectionFailed => "Could not connect".into(), _ => "The connection failed".into() },
    }
}
pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn md5(s: &str) -> String { use md5::Digest; hex(&md5::Md5::digest(s.as_bytes())) }
pub fn random(n: usize) -> String { let mut b = vec![0u8; n]; getrandom::fill(&mut b).expect("system randomness"); hex(&b) }
pub fn encode(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
/// A QR code as rows of dark and light.
pub fn qr(s: &str) -> Vec<Vec<bool>> { qrcode::QrCode::new(s).map(|q| { let w = q.width(); q.to_colors().chunks(w).map(|r| r.iter().map(|c| *c == qrcode::Color::Dark).collect()).collect() }).unwrap_or_default() }

pub struct Chart { pub title: String, pub artist: String, pub url: String, pub art: u64 }
/// Apple Music's public list of the most played songs in a country. Nothing about the listener is sent.
pub fn charts(country: &str) -> Result<Vec<Chart>, String> {
    let cc: String = country.chars().filter(|c| c.is_ascii_lowercase()).take(2).collect();
    let v: serde_json::Value = agent(15).get(&format!("https://rss.marketingtools.apple.com/api/v2/{cc}/music/most-played/50/songs.json")).call().map_err(plain)?.into_json().map_err(|e| e.to_string())?;
    let s = |x: &serde_json::Value, k: &str| x[k].as_str().unwrap_or("").to_string();
    let rows: Vec<_> = v["feed"]["results"].as_array().ok_or("No chart")?.iter().map(|x| (s(x, "name"), s(x, "artistName"), s(x, "url"), s(x, "artworkUrl100"))).collect();
    let known: std::collections::HashMap<String, u64> = ao_library::store::load("chart-art.json");
    let (next, got) = (std::sync::atomic::AtomicUsize::new(0), parking_lot::Mutex::new(std::collections::HashMap::new()));
    std::thread::scope(|sc| for _ in 0..5 { sc.spawn(|| while let Some(r) = rows.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
        if let Some(k) = known.get(&r.3).filter(|k| ao_library::art::path(**k).is_some()) { got.lock().insert(r.3.clone(), *k); continue; }
        if !r.3.starts_with("https://") { continue; }
        let mut b = vec![];
        if agent(10).get(&r.3.replace("100x100", "320x320")).call().ok().and_then(|x| std::io::Read::read_to_end(&mut std::io::Read::take(x.into_reader(), 4 << 20), &mut b).ok()).is_some() { let k = ao_library::art::store(&b); if k != 0 { got.lock().insert(r.3.clone(), k); } }
    }); });
    let got = got.into_inner();
    ao_library::store::save("chart-art.json", &got);
    Ok(rows.into_iter().map(|(title, artist, url, a)| Chart { title, artist, url, art: got.get(&a).copied().unwrap_or(0) }).collect())
}
