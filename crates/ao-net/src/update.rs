//! New versions from the project's GitHub releases. A download is only installed when its checksum matches the
//! one GitHub publishes for it.
use crate::{agent, hex, plain};
use serde_json::Value;
use sha2::Digest;
use std::{io::{Read, Write}, path::{Path, PathBuf}};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release { pub version: String, pub title: String, pub notes: String, pub page: String, pub date: String, pub file: Option<Asset> }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asset { pub name: String, pub url: String, pub size: u64, pub sha256: String }

fn parts(v: &str) -> Vec<u64> { v.trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("").split('.').map(|x| x.parse().unwrap_or(0)).collect() }
pub fn newer(a: &str, than: &str) -> bool { let (mut x, mut y) = (parts(a), parts(than)); let n = x.len().max(y.len()); x.resize(n, 0); y.resize(n, 0); x > y }
pub fn good_repo(r: &str) -> bool { let mut p = r.split('/'); let ok = |s: Option<&str>| s.is_some_and(|s| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))); ok(p.next()) && ok(p.next()) && p.next().is_none() }
/// The file this copy of AO can put in its own place.
fn suits(n: &str) -> bool {
    let n = n.to_lowercase();
    if cfg!(target_os = "macos") { return n.ends_with(".zip") && n.contains("mac") && (n.contains("universal") || n.contains(if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" })); }
    if ao_library::store::portable().is_some() { n.ends_with(".zip") && n.contains("windows") && n.contains("portable") } else { n.ends_with(".exe") && n.contains("setup") }
}
/// Where releases are listed. `AO_UPDATES` can name a stand-in on this computer, for testing.
pub fn base() -> String { std::env::var("AO_UPDATES").ok().filter(|u| u.starts_with("http://127.0.0.1:")).unwrap_or("https://api.github.com".into()) }

/// The latest release, whether or not it is newer than this one. `Ok(None)` when nothing is published yet.
pub fn latest(base: &str, repo: &str) -> Result<Option<Release>, String> {
    if !good_repo(repo) { return Err("Write the repository as owner/name".into()); }
    let r = match agent(15).get(&format!("{base}/repos/{repo}/releases/latest")).set("Accept", "application/vnd.github+json").call() { Ok(r) => r, Err(ureq::Error::Status(404, _)) => return Ok(None), Err(e) => return Err(plain(e)) };
    let v: Value = r.into_json().map_err(|e| e.to_string())?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    // Only files of this project's own releases.
    let ours = if base.starts_with("https://") { format!("https://github.com/{repo}/releases/download/") } else { base.to_string() };
    let file = v["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"].as_str().is_some_and(suits) && x["browser_download_url"].as_str().is_some_and(|u| u.to_lowercase().starts_with(&ours.to_lowercase())))).map(|x| Asset { name: x["name"].as_str().unwrap_or("").into(), url: x["browser_download_url"].as_str().unwrap_or("").into(), size: x["size"].as_u64().unwrap_or(0), sha256: x["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").into() });
    Ok(Some(Release { version: s("tag_name").trim_start_matches('v').into(), title: s("name"), notes: s("body"), page: s("html_url"), date: s("published_at").chars().take(10).collect(), file }))
}
pub fn download(a: &Asset, dir: &Path, told: impl Fn(f32)) -> Result<PathBuf, String> {
    if a.sha256.len() != 64 { return Err("This release has no checksum, so AO will not install it by itself".into()); }
    let name: String = a.name.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
    let p = dir.join(name.trim_start_matches('.'));
    let mut r = agent(60).get(&a.url).call().map_err(plain)?.into_reader();
    let mut f = std::fs::File::create(&p).map_err(|e| e.to_string())?;
    let (mut h, mut b, mut n) = (sha2::Sha256::new(), vec![0u8; 1 << 16], 0u64);
    loop { let k = r.read(&mut b).map_err(|_| "The download was interrupted".to_string())?; if k == 0 { break; } if n + k as u64 > a.size { break; } h.update(&b[..k]); f.write_all(&b[..k]).map_err(|e| e.to_string())?; n += k as u64; told(n as f32 / a.size.max(1) as f32); }
    drop(f);
    if hex(&h.finalize()) != a.sha256.to_lowercase() { let _ = std::fs::remove_file(&p); return Err("The download does not match its checksum and was thrown away".into()); }
    Ok(p)
}
/// Put the new version in place once this one has quit, then start it if asked.
pub fn install(file: &Path, start: bool) -> Result<(), String> {
    let out = file.with_extension("new"); let _ = std::fs::remove_dir_all(&out); let _ = std::fs::create_dir_all(&out);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    {
        const MOVE: &str = "Move AO to your Applications folder first, then update";
        let app = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).ok_or("Updates work when AO runs as an app from Applications")?.to_path_buf();
        // Opened from the disk image, or shown by macOS from a read-only place.
        if app.starts_with("/Volumes") || app.to_string_lossy().contains("/AppTranslocation/") { return Err(MOVE.into()); }
        let near = app.parent().ok_or(MOVE)?.join(format!(".ao-update-{}", std::process::id()));
        if std::fs::create_dir(&near).is_err() { return Err("AO may not change the folder it is in. Download the new version from the website instead.".into()); }
        let _ = std::fs::remove_dir(&near);
        let run = |c: &str, a: &[&std::ffi::OsStr]| std::process::Command::new(c).args(a).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        run("/usr/bin/ditto", &["-x".as_ref(), "-k".as_ref(), file.as_ref(), out.as_ref()]).ok_or("The download could not be unpacked")?;
        let new = std::fs::read_dir(&out).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "app")).ok_or("The download holds no app")?;
        run("/usr/bin/codesign", &["--verify".as_ref(), "--deep".as_ref(), "--strict".as_ref(), new.as_ref()]).ok_or("The new version is damaged")?;
        let name = |a: &Path| run("/usr/bin/plutil", &["-extract".as_ref(), "CFBundleIdentifier".as_ref(), "raw".as_ref(), a.join("Contents/Info.plist").as_ref()]);
        if name(&new).is_none() || name(&new) != name(&app) { return Err("The download is not Aural Overdrive".into()); }
        // The old version steps aside first, and returns if the new one cannot take its place.
        let sh = "n=0; while kill -0 \"$1\" 2>/dev/null; do n=$((n+1)); [ $n -gt 150 ] && exit 1; sleep 0.2; done; rm -rf \"$2.old\"; mv \"$2\" \"$2.old\" && { ditto \"$3\" \"$2\" && rm -rf \"$2.old\" || { rm -rf \"$2\"; mv \"$2.old\" \"$2\"; }; }; [ \"$4\" = start ] && open \"$2\"; exit 0";
        std::process::Command::new("/bin/sh").args(["-c", sh, "ao-update", &std::process::id().to_string()]).arg(&app).arg(&new).arg(if start { "start" } else { "stay" }).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        if ao_library::store::portable().is_none() {
            // The installer waits for AO to close and starts it again itself.
            let mut c = std::process::Command::new(file); c.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]); if start { c.arg("/AOSTART=1"); }
            return c.spawn().map(|_| ()).map_err(|e| e.to_string());
        }
        // Windows 10 and later unpack zip files with their own tar.
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("tar.exe");
        if !std::process::Command::new(tar).arg("-xf").arg(file).arg("-C").arg(&out).status().map(|s| s.success()).unwrap_or(false) { return Err("The download could not be unpacked".into()); }
        let dir = exe.parent().ok_or("AO cannot find its own folder")?;
        // The zip holds one folder.
        let new = std::fs::read_dir(&out).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.join(PROGRAM).is_file()).ok_or("The download holds no app")?;
        // A running program can be renamed but not replaced. It is cleared away at the next start.
        let old = dir.join(OLD); let _ = std::fs::remove_file(&old);
        std::fs::rename(&exe, &old).map_err(|_| "AO may not change the folder it is in".to_string())?;
        if let Err(e) = std::fs::copy(new.join(PROGRAM), &exe) { let _ = std::fs::remove_file(&exe); let _ = std::fs::rename(&old, &exe); return Err(e.to_string()); }
        for f in std::fs::read_dir(&new).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && p.file_name() != Some(PROGRAM.as_ref())) { if let Some(n) = f.file_name() { let _ = std::fs::copy(&f, dir.join(n)); } }
        if start { std::process::Command::new(&exe).arg("--after-update").spawn().map_err(|e| e.to_string())?; }
        Ok(())
    }
}
#[cfg(not(target_os = "macos"))]
const PROGRAM: &str = "Aural Overdrive.exe";
#[cfg(not(target_os = "macos"))]
const OLD: &str = "Aural Overdrive.old.exe";
/// Clear away what the last update left behind.
pub fn tidy(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
    #[cfg(not(target_os = "macos"))]
    if let Some(o) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(OLD))).filter(|o| o.exists()) { for _ in 0..20 { if std::fs::remove_file(&o).is_ok() { break; } std::thread::sleep(std::time::Duration::from_millis(500)); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_and_names() {
        assert!(newer("v1.10.0", "1.9.3") && !newer("1.0", "1.0.0") && !newer("0.9", "1.0"));
        assert!(good_repo("a/b-c.d") && !good_repo("a/b/c") && !good_repo("../x") && !good_repo("a"));
    }
    /// A stand-in for GitHub: one release, one file.
    fn stand_in(body: &'static [u8], digest: String, size: usize, far: bool) -> String {
        use std::io::{BufRead, BufReader};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let b = format!("http://{}", l.local_addr().unwrap()); let me = b.clone();
        std::thread::spawn(move || for c in l.incoming().take(4) {
            let mut c = c.unwrap(); let mut line = String::new(); let mut r = BufReader::new(c.try_clone().unwrap()); r.read_line(&mut line).unwrap();
            loop { let mut h = String::new(); if r.read_line(&mut h).unwrap() < 3 { break; } }
            let name = if cfg!(target_os = "macos") { "AO-9.0.0-mac-universal.zip" } else { "AO-9.0.0-windows-x64-setup.exe" };
            let out = if line.contains("/releases/latest") { serde_json::json!({ "tag_name": "v9.0.0", "name": "Nine", "assets": [{ "name": "AO.dmg", "browser_download_url": format!("{me}/no") }, { "name": name, "size": size, "digest": digest, "browser_download_url": if far { "https://elsewhere.example/x".to_string() } else { format!("{me}/file") } }] }).to_string().into_bytes() } else { body.to_vec() };
            let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len()); let _ = c.write_all(&out);
        });
        b
    }
    #[test]
    fn only_a_matching_file_is_kept() {
        let d = std::env::temp_dir().join(format!("ao-update-test-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        let good = format!("sha256:{}", hex(&sha2::Sha256::digest(b"the new version")));
        let ask = |body: &'static [u8], digest: &str, size: usize, far: bool| { let b = stand_in(body, digest.into(), size, far); latest(&b, "a/b").unwrap().unwrap().file };
        let a = ask(b"the new version", &good, 15, false).unwrap();
        let p = download(&a, &d, |_| {}).unwrap(); assert_eq!(std::fs::read(&p).unwrap(), b"the new version");
        for (body, digest, size) in [(&b"the bad version"[..], good.as_str(), 15), (b"the new version", "", 15), (b"the new version and more", &good, 15), (b"the new", &good, 15)] {
            let a = ask(body, digest, size, false).unwrap(); let e = download(&a, &d, |_| {}); assert!(e.is_err(), "{e:?}");
        }
        assert!(ask(b"x", &good, 1, true).is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
