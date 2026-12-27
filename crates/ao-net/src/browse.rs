//! The library as the phone remote sees it: pages of tiles and songs, and the songs behind each one.
use ao_library::{art, show_artists, Library, Track, TrackId};
use serde_json::{json, Value};

/// What belongs to the person rather than to the files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lists { pub lists: Vec<(u64, String, Vec<TrackId>)>, pub loved: Vec<TrackId>, pub recent: Vec<TrackId> }

const PAGE: usize = 60;
fn sleeve(k: u64, album: &str) -> String { format!("{:x}", if k != 0 { k } else { art::blank(album) }) }
fn count(n: usize, one: &str) -> String { format!("{n} {one}{}", if n == 1 { "" } else { "s" }) }
fn length(s: f64) -> String { let m = (s / 60.0).round() as u64; if m >= 60 { format!("{} hr {} min", m / 60, m % 60) } else { format!("{m} min") } }
pub fn song(t: &Track) -> Value { json!({ "id": t.id.to_string(), "title": t.title, "artist": show_artists(&t.artist), "art": sleeve(t.art, &t.album), "secs": t.secs, "n": t.track_no }) }
fn album(a: &ao_library::Album) -> Value { json!({ "k": "album", "id": a.key.to_string(), "title": a.title, "sub": show_artists(&a.artist), "art": sleeve(a.art, &a.title) }) }
fn artist(a: &ao_library::Artist) -> Value { json!({ "k": "artist", "id": a.key.to_string(), "title": a.name, "sub": count(a.tracks.len(), "song"), "art": sleeve(a.art, &a.name) }) }
fn cover(lib: &Library, ids: &[TrackId], name: &str) -> String { ids.iter().filter_map(|i| lib.get(*i)).find(|t| t.art != 0).map(|t| sleeve(t.art, "")).unwrap_or_else(|| sleeve(0, name)) }
fn by_title(lib: &Library) -> Vec<TrackId> { let mut v: Vec<&Track> = lib.tracks.iter().collect(); v.sort_by_cached_key(|t| (t.title.to_lowercase(), t.id)); v.into_iter().map(|t| t.id).collect() }
fn held(lib: &Library, ids: &[TrackId]) -> Vec<TrackId> { ids.iter().copied().filter(|i| lib.get(*i).is_some()).collect() }
/// The person's lists that hold something: favourites and recent first, then playlists.
fn lists(lib: &Library, l: &Lists) -> Vec<(&'static str, u64, String, Vec<TrackId>)> {
    [("loved", 0, "Favourites".to_string(), &l.loved), ("recent", 0, "Recently played".into(), &l.recent)].into_iter().chain(l.lists.iter().map(|(i, n, t)| ("list", *i, n.clone(), t))).map(|(k, i, n, t)| (k, i, n, held(lib, t))).filter(|x| x.0 == "list" || !x.3.is_empty()).collect()
}

/// One page of a tab, from item `from`.
pub fn page(lib: &Library, l: &Lists, kind: &str, from: usize) -> Value {
    fn cut(v: Vec<Value>, total: usize) -> Value { json!({ "total": total, "items": v }) }
    match kind {
        "albums" => { let mut v: Vec<_> = lib.albums.iter().collect(); v.sort_by_cached_key(|a| (a.title.to_lowercase(), a.key)); cut(v.iter().skip(from).take(PAGE).map(|a| album(a)).collect(), v.len()) }
        "artists" => { let mut v: Vec<_> = lib.artists.iter().collect(); v.sort_by_cached_key(|a| (a.name.to_lowercase(), a.key)); cut(v.iter().skip(from).take(PAGE).map(|a| artist(a)).collect(), v.len()) }
        "songs" => { let v = by_title(lib); cut(v.iter().skip(from).take(PAGE).filter_map(|i| lib.get(*i)).map(song).collect(), v.len()) }
        "lists" => { let v = lists(lib, l); cut(v.iter().skip(from).take(PAGE).map(|(k, i, n, t)| json!({ "k": k, "id": i.to_string(), "title": n, "sub": count(t.len(), "song"), "art": cover(lib, t, n) })).collect(), v.len()) }
        _ => cut(vec![], 0),
    }
}
pub fn find(lib: &Library, q: &str) -> Value {
    let (t, a, p) = lib.search(q);
    json!({ "songs": t.iter().take(60).filter_map(|i| lib.get(*i)).map(song).collect::<Vec<_>>(), "albums": a.iter().take(16).filter_map(|k| lib.album(*k)).map(album).collect::<Vec<_>>(), "artists": p.iter().take(16).filter_map(|k| lib.artist(*k)).map(artist).collect::<Vec<_>>() })
}
/// The songs behind a tile, in the order they play.
pub fn tracks(lib: &Library, l: &Lists, kind: &str, id: u64) -> Option<Vec<TrackId>> {
    match kind {
        "album" => lib.album(id).map(|a| a.tracks.clone()),
        "artist" => lib.artist(id).map(|a| a.tracks.clone()),
        "songs" => Some(by_title(lib)),
        k => lists(lib, l).into_iter().find(|x| x.0 == k && x.1 == id).map(|x| x.3),
    }
}
pub fn open(lib: &Library, l: &Lists, kind: &str, id: u64) -> Option<Value> {
    let ids = tracks(lib, l, kind, id)?;
    let t: Vec<&Track> = ids.iter().filter_map(|i| lib.get(*i)).collect();
    let sum = format!("{} · {}", count(t.len(), "song"), length(t.iter().map(|t| t.secs).sum()));
    let (title, sub, pic, meta, albums) = match kind {
        "album" => { let a = lib.album(id)?; (a.title.clone(), show_artists(&a.artist), sleeve(a.art, &a.title), if a.year > 0 { format!("{} · {sum}", a.year) } else { sum }, vec![]) }
        "artist" => { let a = lib.artist(id)?; let mut v: Vec<&ao_library::Album> = vec![]; for i in &ids { if let Some(x) = lib.album_of.get(i).map(|n| &lib.albums[*n]) { if !v.iter().any(|y| y.key == x.key) { v.push(x); } } } v.sort_by_key(|x| std::cmp::Reverse(x.year)); (a.name.clone(), count(v.len(), "album"), sleeve(a.art, &a.name), sum, v.into_iter().map(album).collect()) }
        k => { let x = lists(lib, l).into_iter().find(|x| x.0 == k && x.1 == id)?; let c = cover(lib, &x.3, &x.2); (x.2, if k == "list" { "Playlist" } else { "" }.into(), c, sum, vec![]) }
    };
    Some(json!({ "title": title, "sub": sub, "art": pic, "meta": meta, "albums": albums, "tracks": t.into_iter().map(song).collect::<Vec<_>>() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tiles_open_and_lists_skip_what_is_gone() {
        let t = |id: u64, title: &str, album: &str| Track { id, title: title.into(), album: album.into(), artist: "Someone".into(), secs: 60.0, ..Default::default() };
        let lib = Library::build(vec![t(1, "b", "One"), t(2, "A", "One"), t(3, "c", "Two")]);
        let l = Lists { lists: vec![(7, "Mine".into(), vec![3, 99, 1])], loved: vec![], recent: vec![2] };
        let s = page(&lib, &l, "songs", 0);
        assert_eq!((s["total"].as_u64(), s["items"][0]["title"].as_str()), (Some(3), Some("A")));
        assert_eq!(page(&lib, &l, "albums", 1)["items"].as_array().unwrap().len(), 1);
        let v = page(&lib, &l, "lists", 0); assert_eq!((v["total"].as_u64(), v["items"][0]["title"].as_str()), (Some(2), Some("Recently played")));
        assert_eq!(tracks(&lib, &l, "list", 7), Some(vec![3, 1]));
        for a in page(&lib, &l, "albums", 0)["items"].as_array().unwrap() { let id = a["id"].as_str().unwrap().parse().unwrap(); assert!(open(&lib, &l, "album", id).unwrap()["tracks"].as_array().unwrap().len() > 0); }
        let who = lib.artists[0].key; assert_eq!(open(&lib, &l, "artist", who).unwrap()["albums"].as_array().unwrap().len(), 2);
        assert!(open(&lib, &l, "album", 5).is_none() && open(&lib, &l, "nonsense", 0).is_none());
    }
}
