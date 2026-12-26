//! Finds a missing cover online and puts it inside the music file itself.
//! The file is never edited in place: a copy is tagged, checked packet by packet against the original, then swapped in.
use crate::*;
use lofty::{config::{ParseOptions, WriteOptions}, file::{AudioFile, FileType, TaggedFileExt}, picture::{MimeType, Picture, PictureType}, probe::Probe};
use std::{collections::hash_map::DefaultHasher, fs::File, hash::Hasher, path::{Path, PathBuf}};

/// "Album (Deluxe) - Single" and "Album" name the same sleeve.
fn bare(s: &str) -> String {
    let l = s.to_lowercase();
    let l = [" - single", " - ep"].iter().fold(l.as_str(), |a, e| a.strip_suffix(e).unwrap_or(a));
    let c = l.split(['(', '[']).next().filter(|x| !x.trim().is_empty()).unwrap_or(l);
    norm(c)
}
/// How sure we are that a search result is this track's own release: 0 means no.
pub fn score(t: &Track, artist: &str, album: &str, song: &str) -> u32 {
    let (a, b) = (norm(&primary_artist(&t.artist)), norm(artist));
    if a.is_empty() || b.is_empty() || !(b.contains(&a) || a.contains(&b)) { return 0; }
    let same = |x: &str, y: &str| { let (x, y) = (bare(x), bare(y)); !x.is_empty() && x == y };
    if same(&t.album, album) && !t.album.is_empty() { 3 } else if same(&t.title, song) && (t.album == t.title || t.album.is_empty()) { 2 } else { 0 }
}
/// Ask Apple's public catalogue. `Ok(None)` when nothing matches well enough.
pub fn find(t: &Track) -> Result<Option<Vec<u8>>, String> {
    if t.artist == "Unknown artist" || t.title.is_empty() { return Ok(None); }
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(15)).user_agent("desktop-music-player/0.1").tls_connector(std::sync::Arc::new(tls)).build();
    let who = primary_artist(&t.artist);
    for (kind, what) in [("album", &t.album), ("song", &t.title)] {
        let v: serde_json::Value = agent.get("https://itunes.apple.com/search").query("media", "music").query("limit", "12").query("entity", kind).query("term", &format!("{who} {what}")).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
        let s = |x: &serde_json::Value, k: &str| x[k].as_str().unwrap_or("").to_string();
        let best = v["results"].as_array().into_iter().flatten().map(|x| (score(t, &s(x, "artistName"), &s(x, "collectionName"), &s(x, "trackName")), s(x, "artworkUrl100"))).filter(|x| x.0 > 0 && x.1.starts_with("https://")).max_by_key(|x| x.0);
        if let Some((_, u)) = best {
            let mut b = Vec::new();
            std::io::Read::read_to_end(&mut std::io::Read::take(agent.get(&u.replace("100x100", "1000x1000")).call().map_err(|e| e.to_string())?.into_reader(), 12 << 20), &mut b).map_err(|e| e.to_string())?;
            if image::load_from_memory(&b).is_ok_and(|i| i.width() >= 200) { return Ok(Some(b)); }
        }
    }
    Ok(None)
}

/// A fingerprint of the audio alone.
fn sound(p: &Path) -> Result<u64, String> { ao_engine::source::packets(p, &mut |h: &mut DefaultHasher, b: &[u8]| h.write(b)) }
fn words(p: &Path) -> Vec<String> { scan::tag_of(p).map(|(f, _)| f.tags().iter().flat_map(|t| t.items()).map(|i| format!("{:?}={:?}", i.key(), i.value())).collect()).unwrap_or_default() }

/// Put `cover` into the file. The original stays untouched unless every check passes.
pub fn embed(p: &Path, cover: &[u8]) -> Result<(), String> {
    let e = |x: &dyn std::fmt::Display| x.to_string();
    let meta = std::fs::metadata(p).map_err(|x| e(&x))?;
    if meta.permissions().readonly() { return Err("The file is read-only".into()); }
    let kind = Probe::open(p).and_then(|x| Ok(x.guess_file_type()?)).map_err(|x| e(&x))?.file_type().ok_or("Unknown file type")?;
    let mime = if cover.starts_with(&[0x89, b'P']) { MimeType::Png } else { MimeType::Jpeg };
    let pic = Picture::new_unchecked(PictureType::CoverFront, Some(mime), None, cover.to_vec());
    let tmp: PathBuf = p.with_file_name(format!(".ao-{:016x}.{}", hash(&p.to_string_lossy()), p.extension().and_then(|x| x.to_str()).unwrap_or("tmp")));
    struct Gone<'a>(&'a Path);
    impl Drop for Gone<'_> { fn drop(&mut self) { let _ = std::fs::remove_file(self.0); } }
    let _g = Gone(&tmp);
    std::fs::copy(p, &tmp).map_err(|x| e(&x))?;
    // A new tag block takes over from the one players read before, so it starts with everything that one said.
    // WAV files can carry private fields that ID3 has no name for; those stay behind in the block they are in.
    let had = scan::tag_of(p).and_then(|x| x.1).map(|mut t| { if t.tag_type() == lofty::tag::TagType::RiffInfo { t.retain(|i| !matches!(i.key(), lofty::tag::ItemKey::Unknown(_))); } t });
    let (o, w) = (ParseOptions::new(), WriteOptions::default());
    let mut f = File::open(&tmp).map_err(|x| e(&x))?;
    let r: Result<(), lofty::error::LoftyError> = (|| {
        macro_rules! id3 { ($t:ty) => {{ let mut a = <$t>::read_from(&mut f, o)?; if a.id3v2().is_none() { a.set_id3v2(had.clone().map(Into::into).unwrap_or_default()); } a.id3v2_mut().unwrap().insert_picture(pic); a.save_to_path(&tmp, w)?; }}; }
        macro_rules! vorbis { ($t:ty) => {{ use lofty::ogg::OggPictureStorage; let mut a = <$t>::read_from(&mut f, o)?; a.vorbis_comments_mut().insert_picture(pic, None)?; a.save_to_path(&tmp, w)?; }}; }
        match kind {
            FileType::Flac => { use lofty::ogg::OggPictureStorage; let mut a = lofty::flac::FlacFile::read_from(&mut f, o)?; a.insert_picture(pic, None)?; a.save_to_path(&tmp, w)?; }
            FileType::Mpeg => id3!(lofty::mpeg::MpegFile), FileType::Wav => id3!(lofty::iff::wav::WavFile), FileType::Aiff => id3!(lofty::iff::aiff::AiffFile), FileType::Aac => id3!(lofty::aac::AacFile),
            FileType::Mp4 => { let mut a = lofty::mp4::Mp4File::read_from(&mut f, o)?; if a.ilst().is_none() { a.set_ilst(had.clone().map(Into::into).unwrap_or_default()); } a.ilst_mut().unwrap().insert_picture(pic); a.save_to_path(&tmp, w)?; }
            FileType::Vorbis => vorbis!(lofty::ogg::VorbisFile), FileType::Opus => vorbis!(lofty::ogg::OpusFile),
            _ => return Err(lofty::error::LoftyError::new(lofty::error::ErrorKind::UnsupportedTag)),
        }
        Ok(())
    })();
    r.map_err(|_| "This kind of file cannot hold a cover".to_string())?;
    drop(f);
    if sound(p)? != sound(&tmp)? { return Err("The audio would have changed, so the file was left alone".into()); }
    let front = |p: &Path| scan::tag_of(p).and_then(|x| x.1).map(|t| { use lofty::tag::Accessor; (t.title().map(|x| x.to_string()), t.artist().map(|x| x.to_string()), t.album().map(|x| x.to_string())) }).unwrap_or_default();
    if front(p) != front(&tmp) { return Err("A tag would have changed, so the file was left alone".into()); }
    let after = words(&tmp);
    if words(p).iter().any(|x| !after.contains(x)) { return Err("A tag would have been lost, so the file was left alone".into()); }
    if !scan::tag_of(&tmp).is_some_and(|(f, _)| f.tags().iter().any(|t| t.pictures().iter().any(|x| x.data() == cover))) { return Err("The cover did not take, so the file was left alone".into()); }
    // Changed by something else while we worked: leave it.
    let now = std::fs::metadata(p).map_err(|x| e(&x))?;
    if (now.len(), now.modified().ok()) != (meta.len(), meta.modified().ok()) { return Err("The file is in use".into()); }
    File::options().write(true).open(&tmp).and_then(|f| f.sync_all()).map_err(|x| e(&x))?;
    std::fs::rename(&tmp, p).map_err(|_| "The file is in use".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn jpeg() -> Vec<u8> { let mut b = vec![]; image::codecs::jpeg::JpegEncoder::new(&mut b).encode_image(&image::RgbImage::from_fn(300, 300, |x, y| image::Rgb([x as u8, y as u8, 90]))).unwrap(); b }
    #[test]
    fn cover_goes_in_and_nothing_else_moves() {
        let d = std::env::temp_dir().join(format!("ao-covers-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        let cover = jpeg();
        for (ext, args) in [("flac", vec!["-c:a", "flac"]), ("mp3", vec!["-c:a", "libmp3lame"]), ("m4a", vec!["-c:a", "aac"]), ("wav", vec![]), ("aiff", vec!["-write_id3v2", "1"]), ("ogg", vec!["-c:a", "libvorbis", "-ac", "2"]), ("opus", vec!["-c:a", "libopus"])] {
            let f = d.join(format!("a.{ext}"));
            let ok = std::process::Command::new("ffmpeg").args(["-y", "-v", "error", "-f", "lavfi", "-i", "sine=440:duration=2", "-metadata", "title=Tone", "-metadata", "artist=Me", "-metadata", "comment=keep me"]).args(&args).arg(&f).status().map(|s| s.success()).unwrap_or(false);
            if !ok { eprintln!("no encoder for {ext}, skipped"); continue; }
            let before = sound(&f).unwrap();
            embed(&f, &cover).unwrap_or_else(|e| panic!("{ext}: {e}"));
            assert_eq!(before, sound(&f).unwrap(), "{ext}");
            let t = scan::read(&f).unwrap();
            assert!(t.art != 0 && t.title == "Tone" && t.artist == "Me", "{ext} {t:?}");
        }
        assert_eq!(std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".ao-")).count(), 0);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn only_sure_matches_count() {
        let t = Track { title: "Halo".into(), artist: "Beyonce".into(), album: "One (Deluxe)".into(), ..Default::default() };
        assert_eq!((score(&t, "Beyonce", "One", ""), score(&t, "Tribute Band", "One", ""), score(&t, "Beyonce", "Greatest Hits", "Halo")), (3, 0, 0));
        let s = Track { album: "Halo".into(), ..t }; assert_eq!(score(&s, "Beyonce", "Greatest Hits", "Halo"), 2);
    }
}
