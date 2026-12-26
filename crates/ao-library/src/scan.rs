use crate::*;
use ao_engine::source::{self, EXTENSIONS};
use lofty::{file::{AudioFile, TaggedFileExt}, picture::PictureType, probe::Probe, tag::{Accessor, ItemKey, Tag}};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{atomic::{AtomicUsize, Ordering::*}, Mutex}, time::{SystemTime, UNIX_EPOCH}};

#[derive(Default)]
pub struct Progress { pub done: AtomicUsize, pub total: AtomicUsize }

fn secs(t: std::io::Result<SystemTime>) -> u64 { t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0) }

/// Bring the library in line with the folders. Unchanged files are reused without being opened.
/// Tracks under a folder that is missing right now (an unplugged drive) are kept.
pub fn scan(folders: &[PathBuf], old: Vec<Track>, prog: &Progress) -> Vec<Track> {
    let mut known: HashMap<PathBuf, Track> = old.into_iter().map(|t| (t.path.clone(), t)).collect();
    let mut files = Vec::new();
    for f in folders {
        if !f.exists() { continue; }
        files.extend(walkdir::WalkDir::new(f).follow_links(true).into_iter().flatten().filter(|e| e.file_type().is_file()).map(|e| e.into_path()).filter(|p| {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            !n.starts_with("._") && p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        }));
    }
    files.sort();
    files.dedup();
    prog.total.store(files.len(), Relaxed);
    let (mut out, mut todo) = (Vec::with_capacity(files.len()), Vec::new());
    for p in files {
        let m = std::fs::metadata(&p).ok();
        let (mt, sz) = (m.as_ref().map(|m| secs(m.modified())).unwrap_or(0), m.map(|m| m.len()).unwrap_or(0));
        match known.remove(&p) {
            Some(t) if t.mtime == mt && t.size == sz => { out.push(t); prog.done.fetch_add(1, Relaxed); }
            prev => todo.push((p, mt, sz, prev.map(|t| t.added))),
        }
    }
    out.extend(known.into_values().filter(|t| folders.iter().any(|f| t.path.starts_with(f) && !f.exists())));
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    // Disk-bound; a few workers keep an SSD busy without starving playback.
    std::thread::scope(|s| for _ in 0..4 {
        s.spawn(|| while let Some((p, mt, sz, added)) = todo.get(next.fetch_add(1, Relaxed)) {
            if let Some(mut t) = read(p) {
                t.mtime = *mt; t.size = *sz; t.added = added.unwrap_or_else(|| secs(Ok(SystemTime::now())));
                found.lock().unwrap().push(t);
            }
            prog.done.fetch_add(1, Relaxed);
        });
    });
    out.extend(found.into_inner().unwrap());
    out
}

pub(crate) fn tag_of(p: &Path) -> Option<(lofty::file::TaggedFile, Option<Tag>)> {
    let f = Probe::open(p).ok()?.guess_file_type().ok()?.read().ok()?;
    let t = f.primary_tag().or_else(|| f.first_tag()).cloned();
    Some((f, t))
}

/// "03 - Artist - Title.flac" and friends.
fn from_name(p: &Path) -> (Option<String>, String) {
    let s = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled").replace('_', " ");
    let s = s.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(['.', '-', ' ']).trim();
    match s.split_once(" - ") { Some((a, t)) => (Some(a.trim().into()), t.trim().into()), None => (None, s.to_string()) }
}

pub fn read(p: &Path) -> Option<Track> {
    let mut t = Track { id: hash(&p.to_string_lossy()), path: p.into(), ..Default::default() };
    if let Some((f, tag)) = tag_of(p) {
        let pr = f.properties();
        t.bitrate = pr.audio_bitrate().unwrap_or(0);
        t.secs = pr.duration().as_secs_f64();
        if let Some(g) = &tag {
            // Several ARTIST fields become one ";"-separated value.
            let many = |k: &ItemKey| g.get_strings(k).collect::<Vec<_>>().join(";");
            t.title = g.title().unwrap_or_default().trim().into();
            t.artist = many(&ItemKey::TrackArtist);
            t.album = g.album().unwrap_or_default().trim().into();
            t.album_artist = many(&ItemKey::AlbumArtist);
            t.genre = g.genre().unwrap_or_default().into();
            t.year = g.year().or_else(|| g.get_string(&ItemKey::RecordingDate).and_then(|d| d.get(..4)?.parse().ok())).unwrap_or(0);
            t.track_no = g.track().unwrap_or(0);
            t.disc_no = g.disk().unwrap_or(1);
            let num = |k: &ItemKey| g.get_string(k).and_then(|s| s.trim().trim_end_matches(|c: char| c.is_alphabetic() || c == ' ').parse::<f64>().ok());
            t.rg_track = num(&ItemKey::ReplayGainTrackGain); t.rg_track_peak = num(&ItemKey::ReplayGainTrackPeak);
            t.rg_album = num(&ItemKey::ReplayGainAlbumGain); t.rg_album_peak = num(&ItemKey::ReplayGainAlbumPeak);
            t.has_lyrics = g.get_string(&ItemKey::Lyrics).is_some_and(|l| !l.trim().is_empty());
        }
        t.art = tag_art(&f);
    }
    let s = source::open(p, false).ok()?;
    let i = s.info();
    t.codec = i.codec.clone(); t.rate = i.dsd_rate.unwrap_or(i.rate); t.bits = i.bits; t.channels = i.channels; t.lossy = i.lossy; t.dsd = i.dsd_rate.is_some();
    if i.frames > 0 { t.secs = i.secs(); }
    if t.bitrate == 0 && t.secs > 0.0 { t.bitrate = (std::fs::metadata(p).ok()?.len() as f64 * 8.0 / t.secs / 1000.0) as u32; }
    if t.art == 0 { t.art = folder_art(p); }
    t.has_lyrics |= p.with_extension("lrc").exists();
    for s in [&mut t.title, &mut t.album, &mut t.artist, &mut t.album_artist, &mut t.genre] { *s = s.split_whitespace().collect::<Vec<_>>().join(" "); }
    let (a, n) = from_name(p);
    if t.title.is_empty() { t.title = n; if t.artist.is_empty() { t.artist = a.unwrap_or_default(); } }
    if t.artist.is_empty() { t.artist = if t.album_artist.is_empty() { "Unknown artist".into() } else { t.album_artist.clone() }; }
    if t.album.is_empty() { t.album = t.title.clone(); }
    Some(t)
}
fn tag_art(f: &lofty::file::TaggedFile) -> u64 { f.tags().iter().flat_map(|g| g.pictures()).max_by_key(|p| (p.pic_type() == PictureType::CoverFront, p.data().len())).map(|p| art::store(p.data())).unwrap_or(0) }
/// Read a track's cover again after the display cache has been cleared.
pub fn restore_art(p: &Path) { if tag_of(p).map_or(0, |(f, _)| tag_art(&f)) == 0 { folder_art(p); } }
fn folder_art(p: &Path) -> u64 {
    let Some(d) = p.parent() else { return 0 };
    ["cover", "folder", "front", "Cover", "Folder"].iter().flat_map(|n| ["jpg", "png", "jpeg", "webp"].map(|e| d.join(format!("{n}.{e}")))).find_map(|f| std::fs::read(f).ok()).map(|b| art::store(&b)).unwrap_or(0)
}
