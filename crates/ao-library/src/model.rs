use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

pub type TrackId = u64;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub id: TrackId, pub path: PathBuf, pub mtime: u64, pub size: u64, pub added: u64,
    pub title: String, pub artist: String, pub album: String, pub album_artist: String, pub genre: String,
    pub year: u32, pub track_no: u32, pub disc_no: u32, pub secs: f64,
    pub codec: String, pub rate: u32, pub bits: u32, pub channels: u32, pub bitrate: u32, pub lossy: bool, pub dsd: bool,
    pub rg_track: Option<f64>, pub rg_track_peak: Option<f64>, pub rg_album: Option<f64>, pub rg_album_peak: Option<f64>,
    /// Artwork cache key, 0 = none.
    pub art: u64,
    pub has_lyrics: bool,
}
impl Track {
    pub fn hires(&self) -> bool { self.dsd || (!self.lossy && (self.rate > 48_000 || self.bits > 16)) }
    /// Lives on a music server rather than on this computer.
    pub fn remote(&self) -> bool { self.path.to_str().is_some_and(|p| p.starts_with("ao:")) }
    /// "FLAC 24/96"
    pub fn format(&self) -> String {
        if self.dsd { self.codec.clone() }
        else if self.lossy { if self.bitrate > 0 { format!("{} {}k", self.codec, self.bitrate) } else { self.codec.clone() } }
        else { format!("{} {}/{}", self.codec, self.bits, short_rate(self.rate)) }
    }
}
pub fn short_rate(r: u32) -> String { let k = r as f64 / 1000.0; if k.fract() == 0.0 { format!("{k:.0}") } else { format!("{k:.1}") } }

#[derive(Clone, Debug)]
pub struct Album { pub key: u64, pub title: String, pub artist: String, pub year: u32, pub tracks: Vec<TrackId>, pub art: u64, pub added: u64, pub quality: (u32, u32) }
#[derive(Clone, Debug)]
pub struct Artist { pub key: u64, pub name: String, pub tracks: Vec<TrackId>, pub albums: usize, pub art: u64 }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist { pub id: u64, pub name: String, pub tracks: Vec<TrackId>, /** imported entries that are not in the library, as "Artist - Title" */ pub missing: Vec<String> }

/// Split a multi-artist tag on unambiguous separators only. "Tyler, the Creator" and
/// "Earth, Wind & Fire" contain commas and ampersands, so those never split.
pub fn split_artists(s: &str) -> Vec<String> {
    let mut parts = vec![s.to_string()];
    for sep in [";", " / ", "\0", " feat. ", " ft. ", " Feat. ", " featuring "] { parts = parts.iter().flat_map(|p| p.split(sep).map(str::to_string).collect::<Vec<_>>()).collect(); }
    parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}
pub fn primary_artist(s: &str) -> String { split_artists(s).into_iter().next().unwrap_or_else(|| "Unknown artist".into()) }
pub fn show_artists(s: &str) -> String { split_artists(s).join(", ") }

/// Everything browsable, derived from the flat track list.
#[derive(Default)]
pub struct Library { pub tracks: Vec<Track>, pub by_id: HashMap<TrackId, usize>, pub albums: Vec<Album>, pub album_of: HashMap<TrackId, usize>, pub artists: Vec<Artist>, /** each track's first credited artist */ pub lead: HashMap<TrackId, u64>, pub genres: Vec<Group>, pub years: Vec<Group>, pub folders: Vec<Group> }
/// A genre, a decade or a folder.
#[derive(Clone, Debug, Default)]
pub struct Group { pub key: u64, pub name: String, pub tracks: Vec<TrackId>, pub art: Vec<u64> }
fn groups<'a>(tracks: &'a [Track], of: impl Fn(&'a Track) -> Vec<String>) -> Vec<Group> {
    let mut m: std::collections::BTreeMap<String, Group> = Default::default();
    for t in tracks { for n in of(t) { let g = m.entry(n.to_lowercase()).or_insert_with(|| Group { key: crate::hash(&n.to_lowercase()), name: n.clone(), ..Default::default() }); g.tracks.push(t.id); if t.art != 0 && g.art.len() < 4 && !g.art.contains(&t.art) { g.art.push(t.art); } } }
    m.into_values().collect()
}
/// "Pop; Rock", "Pop/Rock" and "Pop, Rock" are two genres each.
pub fn split_genres(s: &str) -> Vec<String> { s.split([';', '/', ',', '\0']).map(str::trim).filter(|x| !x.is_empty()).map(str::to_string).collect() }

/// Spelling-proof form of a name: "A. R. Rahman", "A.R. Rahman" and "A R Rahman" are one artist.
pub fn norm(s: &str) -> String { let n: String = s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || (!c.is_ascii() && !c.is_whitespace())).collect(); if n.is_empty() { s.to_lowercase() } else { n } }
/// Split "A, B & C" only when the library also knows one of them alone, so "Tyler, The Creator" stays whole.
fn credits(s: &str, known: &std::collections::HashSet<String>) -> Vec<String> {
    split_artists(s).into_iter().flat_map(|p| {
        let parts: Vec<String> = p.split(", ").flat_map(|x| x.split(" & ")).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        if parts.len() > 1 && !known.contains(&norm(&p)) && parts.iter().any(|x| known.contains(&norm(x))) { parts } else { vec![p] }
    }).collect()
}

fn sort_key(s: &str) -> String { let l = s.to_lowercase(); l.strip_prefix("the ").unwrap_or(&l).trim_start_matches(|c: char| !c.is_alphanumeric()).to_string() }

impl Library {
    pub fn build(mut tracks: Vec<Track>) -> Self {
        tracks.sort_by_cached_key(|t| (sort_key(&t.title), t.id));
        let by_id = tracks.iter().enumerate().map(|(i, t)| (t.id, i)).collect::<HashMap<_, _>>();
        let mut al: HashMap<u64, Album> = HashMap::new();
        let mut ar: HashMap<String, Artist> = HashMap::new();
        let mut lead = HashMap::new();
        let mut names: HashMap<String, HashMap<String, usize>> = HashMap::new();
        let mut known: std::collections::HashSet<String> = tracks.iter().flat_map(|t| split_artists(&t.artist).into_iter().chain(split_artists(&t.album_artist))).filter(|n| !n.contains(", ") && !n.contains(" & ")).map(|n| norm(&n)).collect();
        // Names found inside joined credits help take apart others.
        for _ in 0..2 { let more: Vec<String> = tracks.iter().flat_map(|t| credits(&t.artist, &known)).filter(|n| !n.contains(", ") && !n.contains(" & ")).map(|n| norm(&n)).collect(); known.extend(more); }
        for t in &tracks {
            let who = primary_artist(if t.album_artist.is_empty() { &t.artist } else { &t.album_artist });
            let key = crate::hash(&format!("{}\u{1}{}", norm(&t.album), norm(&who)));
            let a = al.entry(key).or_insert_with(|| Album { key, title: t.album.clone(), artist: who.clone(), year: t.year, tracks: vec![], art: 0, added: 0, quality: (0, 0) });
            a.tracks.push(t.id);
            if a.art == 0 { a.art = t.art; }
            a.added = a.added.max(t.added);
            a.quality = a.quality.max((t.bits, t.rate));
            for name in credits(&t.artist, &known).into_iter().chain((!t.album_artist.is_empty()).then(|| credits(&who, &known)).into_iter().flatten()) {
                let k = norm(&name);
                let key = crate::hash(&k);
                lead.entry(t.id).or_insert(key);
                *names.entry(k.clone()).or_default().entry(name.clone()).or_insert(0usize) += 1;
                let r = ar.entry(k).or_insert_with(|| Artist { key, name: name.clone(), tracks: vec![], albums: 0, art: 0 });
                if r.tracks.last() != Some(&t.id) { r.tracks.push(t.id); }
                if r.art == 0 { r.art = t.art; }
            }
        }
        let mut albums: Vec<Album> = al.into_values().collect();
        for a in &mut albums { a.tracks.sort_by_key(|i| { let t = &tracks[by_id[i]]; (t.disc_no, t.track_no, t.title.clone()) }); }
        albums.sort_by_cached_key(|a| (sort_key(&a.title), a.key));
        let album_of: HashMap<_, _> = albums.iter().enumerate().flat_map(|(i, a)| a.tracks.iter().map(move |t| (*t, i))).collect();
        let mut artists: Vec<Artist> = ar.into_values().collect();
        for r in &mut artists { let mut s: Vec<_> = r.tracks.iter().filter_map(|t| album_of.get(t)).collect(); s.sort(); s.dedup(); r.albums = s.len();
            // Show the spelling used most, and the fuller one when it is a tie.
            if let Some((n, _)) = names.get(&norm(&r.name)).and_then(|m| m.iter().max_by_key(|(n, c)| (**c, n.len(), std::cmp::Reverse(n.to_string())))) { r.name = n.clone(); } }
        artists.sort_by_cached_key(|a| sort_key(&a.name));
        let mut genres = groups(&tracks, |t| split_genres(&t.genre));
        genres.sort_by_key(|g| (std::cmp::Reverse(g.tracks.len()), g.name.clone()));
        let mut years = groups(&tracks, |t| if t.year > 1000 { vec![t.year.to_string()] } else { vec![] });
        years.reverse();
        let folders = groups(&tracks, |t| t.path.parent().filter(|_| !t.remote()).map(|p| p.to_string_lossy().to_string()).into_iter().collect());
        Library { tracks, by_id, albums, album_of, artists, lead, genres, years, folders }
    }
    pub fn get(&self, id: TrackId) -> Option<&Track> { self.by_id.get(&id).map(|i| &self.tracks[*i]) }
    pub fn album(&self, key: u64) -> Option<&Album> { self.albums.iter().find(|a| a.key == key) }
    pub fn artist(&self, key: u64) -> Option<&Artist> { self.artists.iter().find(|a| a.key == key) }

    /// Ranked search: every word must match somewhere; prefix and title matches rank first.
    pub fn search(&self, q: &str) -> (Vec<TrackId>, Vec<u64>, Vec<u64>) {
        let words: Vec<String> = q.to_lowercase().split_whitespace().map(str::to_string).collect();
        if words.is_empty() { return Default::default(); }
        let score = |fields: &[(&str, i32)]| -> Option<i32> {
            let low: Vec<(String, i32)> = fields.iter().map(|(f, w)| (f.to_lowercase(), *w)).collect();
            words.iter().map(|w| low.iter().filter_map(|(f, k)| f.find(w.as_str()).map(|i| {
                let edge = i == 0 || !f[..i].ends_with(|c: char| c.is_alphanumeric());
                k * if i == 0 { 4 } else if edge { 3 } else { 1 }
            })).max()).sum::<Option<i32>>()
        };
        fn top<T: Copy>(mut v: Vec<(i32, T)>, n: usize) -> Vec<T> { v.sort_by_key(|x| -x.0); v.into_iter().take(n).map(|x| x.1).collect() }
        (top(self.tracks.iter().filter_map(|t| Some((score(&[(&t.title, 3), (&t.artist, 2), (&t.album, 1), (&t.genre, 1)])?, t.id))).collect(), 200),
         top(self.albums.iter().filter_map(|a| Some((score(&[(&a.title, 3), (&a.artist, 2)])?, a.key))).collect(), 24),
         top(self.artists.iter().filter_map(|a| Some((score(&[(&a.name, 3)])?, a.key))).collect(), 24))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn artist_names_with_commas_stay_whole() {
        assert_eq!(split_artists("Tyler, the Creator"), ["Tyler, the Creator"]);
        assert_eq!(split_artists("Earth, Wind & Fire"), ["Earth, Wind & Fire"]);
        assert_eq!(split_artists("Clean Bandit;Sean Paul;Anne-Marie"), ["Clean Bandit", "Sean Paul", "Anne-Marie"]);
    }
    #[test]
    fn joined_credits() {
        let t = |id, a: &str| Track { id, title: format!("t{id}"), album: format!("al{id}"), artist: a.into(), ..Default::default() };
        let l = Library::build(vec![t(1, "A. R. Rahman"), t(2, "A.R. Rahman, Naresh Iyer"), t(3, "Tyler, The Creator"), t(4, "Earth, Wind & Fire"), t(5, "A. R. Rahman & Jonita Gandhi")]);
        assert_eq!(l.artists.iter().map(|a| (a.name.as_str(), a.tracks.len())).collect::<Vec<_>>(), [("A. R. Rahman", 3), ("Earth, Wind & Fire", 1), ("Jonita Gandhi", 1), ("Naresh Iyer", 1), ("Tyler, The Creator", 1)]);
    }
}
