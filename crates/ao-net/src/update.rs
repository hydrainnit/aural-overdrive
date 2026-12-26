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
fn suits(n: &str) -> bool { let n = n.to_lowercase(); if cfg!(target_os = "macos") { n.ends_with(".zip") && (n.contains("mac") || n.contains("darwin")) && (n.contains("universal") || n.contains(if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" })) } else { n.ends_with(".exe") && n.contains("setup") } }

/// The latest release, whether or not it is newer than this one. `Ok(None)` when nothing is published yet.
pub fn latest(base: &str, repo: &str) -> Result<Option<Release>, String> {
    if !good_repo(repo) { return Err("Write the repository as owner/name".into()); }
    let r = match agent(15).get(&format!("{base}/repos/{repo}/releases/latest")).set("Accept", "application/vnd.github+json").call() { Ok(r) => r, Err(ureq::Error::Status(404, _)) => return Ok(None), Err(e) => return Err(plain(e)) };
    let v: Value = r.into_json().map_err(|e| e.to_string())?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let file = v["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"].as_str().is_some_and(suits))).map(|x| Asset { name: x["name"].as_str().unwrap_or("").into(), url: x["browser_download_url"].as_str().unwrap_or("").into(), size: x["size"].as_u64().unwrap_or(0), sha256: x["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").into() });
    Ok(Some(Release { version: s("tag_name").trim_start_matches('v').into(), title: s("name"), notes: s("body"), page: s("html_url"), date: s("published_at").chars().take(10).collect(), file }))
}
pub fn download(a: &Asset, dir: &Path, told: impl Fn(f32)) -> Result<PathBuf, String> {
    if a.sha256.len() != 64 { return Err("This release has no checksum, so AO will not install it by itself".into()); }
    let name: String = a.name.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
    let p = dir.join(name.trim_start_matches('.'));
    let mut r = agent(60).get(&a.url).call().map_err(plain)?.into_reader();
    let mut f = std::fs::File::create(&p).map_err(|e| e.to_string())?;
    let (mut h, mut b, mut n) = (sha2::Sha256::new(), vec![0u8; 1 << 16], 0u64);
    loop { let k = r.read(&mut b).map_err(|_| "The download was interrupted".to_string())?; if k == 0 { break; } h.update(&b[..k]); f.write_all(&b[..k]).map_err(|e| e.to_string())?; n += k as u64; told(n as f32 / a.size.max(1) as f32); }
    drop(f);
    if hex(&h.finalize()) != a.sha256.to_lowercase() { let _ = std::fs::remove_file(&p); return Err("The download does not match its checksum and was thrown away".into()); }
    Ok(p)
}
/// Put the new version in place once this one has quit, then start it.
pub fn install(file: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let app = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).ok_or("Updates work when AO runs as an app from Applications")?.to_path_buf();
        let out = file.with_extension("new"); let _ = std::fs::remove_dir_all(&out);
        let run = |c: &str, a: &[&std::ffi::OsStr]| std::process::Command::new(c).args(a).status().map(|s| s.success()).unwrap_or(false);
        if !run("/usr/bin/ditto", &["-x".as_ref(), "-k".as_ref(), file.as_ref(), out.as_ref()]) { return Err("The download could not be unpacked".into()); }
        let new = std::fs::read_dir(&out).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "app")).ok_or("The download holds no app")?;
        if !run("/usr/bin/codesign", &["--verify".as_ref(), "--deep".as_ref(), new.as_ref()]) { return Err("The new version is damaged".into()); }
        // The old version steps aside first, and returns if the new one cannot take its place.
        let sh = "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; rm -rf \"$2.old\"; mv \"$2\" \"$2.old\" && { ditto \"$3\" \"$2\" && rm -rf \"$2.old\" || { rm -rf \"$2\"; mv \"$2.old\" \"$2\"; }; }; open \"$2\"";
        std::process::Command::new("/bin/sh").args(["-c", sh, "ao-update", &std::process::id().to_string()]).arg(&app).arg(&new).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    { std::process::Command::new(file).args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"]).spawn().map(|_| ()).map_err(|e| e.to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_and_names() {
        assert!(newer("v1.10.0", "1.9.3") && !newer("1.0", "1.0.0") && !newer("0.9", "1.0"));
        assert!(good_repo("a/b-c.d") && !good_repo("a/b/c") && !good_repo("../x") && !good_repo("a"));
    }
}
