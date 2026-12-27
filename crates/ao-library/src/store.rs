//! Persistence: small JSON files, written atomically.
use crate::*;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{fs, path::PathBuf};

fn home() -> Option<PathBuf> { std::env::var_os("AO_HOME").map(PathBuf::from).or_else(|| portable().cloned()) }
/// The portable Windows version keeps everything in `Data`, beside the program. `portable.txt` marks it.
pub fn portable() -> Option<&'static PathBuf> {
    static P: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    P.get_or_init(|| { let d = std::env::current_exe().ok()?.parent()?.to_path_buf(); (cfg!(windows) && d.join("portable.txt").is_file()).then(|| d.join("Data")) }).as_ref()
}
/// Where everything lives. The first profile keeps its files here; others have a folder each.
pub fn root_dir() -> PathBuf { let d = home().unwrap_or_else(|| dirs::data_dir().unwrap_or_default().join("Aural Overdrive Player")); let _ = fs::create_dir_all(&d); d }
static PROFILE: std::sync::RwLock<u64> = std::sync::RwLock::new(0);
pub fn set_profile(id: u64) { *PROFILE.write().unwrap() = id; }
pub fn profile_dir(id: u64) -> PathBuf { let d = if id == 0 { root_dir() } else { root_dir().join("profiles").join(id.to_string()) }; let _ = fs::create_dir_all(&d); d }
pub fn data_dir() -> PathBuf { profile_dir(*PROFILE.read().unwrap()) }
pub fn cache_dir() -> PathBuf { let d = home().map(|h| h.join("cache")).unwrap_or_else(|| dirs::cache_dir().unwrap_or_default().join("Aural Overdrive Player")); let _ = fs::create_dir_all(&d); d }

/// Where downloads go until the listener picks a place.
pub fn music_dir() -> PathBuf { home().map(|h| h.join("music")).unwrap_or_else(|| dirs::audio_dir().or_else(dirs::home_dir).unwrap_or_default().join("Aural Overdrive")) }

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    let p = data_dir().join(name);
    match fs::read(&p) {
        Err(_) => T::default(),
        Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| { let _ = fs::rename(&p, p.with_extension("damaged")); T::default() }),
    }
}
pub fn save<T: Serialize>(name: &str, v: &T) { save_to(&data_dir().join(name), v); }
pub fn save_to<T: Serialize>(p: &std::path::Path, v: &T) {
    let tmp = p.with_extension("tmp");
    if let Ok(b) = serde_json::to_vec(v) { if fs::write(&tmp, b).is_ok() { let _ = fs::rename(&tmp, p); } }
}

/// What the listener made, as opposed to what the scanner found.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserData { pub favourites: Vec<TrackId>, pub playlists: Vec<Playlist>, pub recent: Vec<TrackId>, pub plays: std::collections::HashMap<TrackId, u32>, pub queue: Vec<TrackId>, pub at: usize, pub secs: f64, /** half stars, 1 to 10 */ pub ratings: std::collections::HashMap<TrackId, u8> }
