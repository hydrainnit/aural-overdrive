//! What was listened to, kept only on this computer: one line of JSON per play.
use crate::{store::data_dir, *};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io::Write};

/// `secs` is time actually heard, not the length of the track. Names are kept so that history survives moved files.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Play { pub at: u64, pub id: TrackId, pub secs: f32, pub title: String, pub artist: String, pub album: String, pub genre: String }

pub fn load() -> Vec<Play> { std::fs::read_to_string(data_dir().join("history.jsonl")).map(|s| s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default() }
pub fn add(p: &Play) { if let (Ok(mut f), Ok(j)) = (std::fs::OpenOptions::new().create(true).append(true).open(data_dir().join("history.jsonl")), serde_json::to_string(p)) { let _ = writeln!(f, "{j}"); } }
pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub plays: usize, pub secs: f64, pub tracks: Vec<(TrackId, String, String, u32, f64)>, pub artists: Vec<(String, f64)>, pub albums: Vec<(String, String, f64)>, pub genres: Vec<(String, f64)>,
    /** seconds by local hour */ pub hours: [f64; 24], /** newest last */ pub days: Vec<f64>, pub streak: u32, pub first_heard: usize,
}
/// `since` in unix seconds; `zone` is the local offset from UTC in seconds.
pub fn stats(all: &[Play], since: u64, now: u64, zone: i64, days: usize) -> Stats {
    let day = |t: u64| (t as i64 + zone).div_euclid(86400);
    let today = day(now);
    let mut s = Stats { days: vec![0.0; days], ..Default::default() };
    let (mut tr, mut ar, mut al, mut ge): (HashMap<TrackId, (String, String, u32, f64)>, HashMap<String, (String, f64)>, HashMap<(String, String), f64>, HashMap<String, f64>) = Default::default();
    let mut seen: HashMap<TrackId, u64> = HashMap::new();
    let mut on = std::collections::HashSet::new();
    for p in all { on.insert(day(p.at)); seen.entry(p.id).and_modify(|x| *x = (*x).min(p.at)).or_insert(p.at); }
    for p in all.iter().filter(|p| p.at >= since) {
        let d = p.secs as f64;
        s.plays += 1; s.secs += d;
        let e = tr.entry(p.id).or_insert_with(|| (p.title.clone(), p.artist.clone(), 0, 0.0)); e.2 += 1; e.3 += d;
        for a in split_artists(&p.artist) { ar.entry(norm(&a)).or_insert((a, 0.0)).1 += d; }
        *al.entry((p.album.clone(), primary_artist(&p.artist))).or_default() += d;
        for g in split_genres(&p.genre) { *ge.entry(g).or_default() += d; }
        s.hours[((p.at as i64 + zone).rem_euclid(86400) / 3600) as usize] += d;
        let back = (today - day(p.at)) as usize;
        if back < days { s.days[days - 1 - back] += d; }
    }
    s.first_heard = seen.values().filter(|t| **t >= since).count();
    // Today does not break a streak until it is over.
    let mut k = if on.contains(&today) { today } else { today - 1 };
    while on.contains(&k) { s.streak += 1; k -= 1; }
    s.tracks = tr.into_iter().map(|(i, x)| (i, x.0, x.1, x.2, x.3)).collect(); s.tracks.sort_by(|a, b| b.4.total_cmp(&a.4).then(a.1.cmp(&b.1)));
    s.artists = ar.into_values().collect(); s.artists.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    s.albums = al.into_iter().map(|((a, b), c)| (a, b, c)).collect(); s.albums.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    s.genres = ge.into_iter().collect(); s.genres.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    s
}
/// Local offset from UTC in seconds.
pub fn zone() -> i64 {
    static Z: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *Z.get_or_init(|| chrono::Local::now().offset().local_minus_utc() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_time_streaks_and_days() {
        let d = 86400u64; let now = 100 * d + 3600 * 10;
        let p = |at, id, secs, a: &str| Play { at, id, secs, title: format!("t{id}"), artist: a.into(), album: "x".into(), genre: "Pop; Rock".into() };
        let v = [p(now - 3 * d, 1, 50.0, "A"), p(now - d, 1, 100.0, "A;B"), p(now, 2, 30.0, "B")];
        let s = stats(&v, 0, now, 0, 7);
        assert_eq!((s.plays, s.streak, s.tracks[0].3, s.artists[0].0.as_str()), (3, 2, 2, "A"));
        assert_eq!(s.days, [0.0, 0.0, 0.0, 50.0, 0.0, 100.0, 30.0]);
        assert_eq!(s.genres.len(), 2); assert_eq!(s.hours[10], 180.0);
        assert_eq!(stats(&v, now - 10, now, 0, 7).first_heard, 1);
    }
}
