//! Last.fm and ListenBrainz. The listener brings their own API key and account; both stay on this computer.
use crate::{agent, md5, plain};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Accounts { pub lastfm_on: bool, pub lastfm_key: String, pub lastfm_secret: String, pub lastfm_session: String, pub lastfm_user: String, pub lb_on: bool, pub lb_token: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Heard { pub title: String, pub artist: String, pub album: String, pub album_artist: String, pub no: u32, pub secs: u32, pub at: u64 }

const LASTFM: &str = "https://ws.audioscrobbler.com/2.0/";
pub fn sign(p: &BTreeMap<String, String>, secret: &str) -> String { md5(&(p.iter().map(|(k, v)| format!("{k}{v}")).collect::<String>() + secret)) }
fn lastfm(a: &Accounts, method: &str, extra: &[(&str, String)]) -> Result<Value, String> {
    let mut p: BTreeMap<String, String> = extra.iter().filter(|x| !x.1.is_empty()).map(|(k, v)| (k.to_string(), v.clone())).collect();
    p.insert("method".into(), method.into()); p.insert("api_key".into(), a.lastfm_key.trim().into());
    if !a.lastfm_session.is_empty() && !method.starts_with("auth") { p.insert("sk".into(), a.lastfm_session.clone()); }
    let s = sign(&p, a.lastfm_secret.trim());
    p.insert("api_sig".into(), s); p.insert("format".into(), "json".into());
    let form: Vec<(&str, &str)> = p.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let v: Value = match agent(15).post(LASTFM).send_form(&form) { Ok(r) | Err(ureq::Error::Status(_, r)) => r.into_json().map_err(|_| "Last.fm sent an unreadable answer".to_string())?, Err(e) => return Err(plain(e)) };
    match v["error"].as_i64() { Some(_) => Err(format!("Last.fm: {}", v["message"].as_str().unwrap_or("refused"))), None => Ok(v) }
}
/// Step one of signing in: a token, and the page on last.fm where the listener approves it.
pub fn lastfm_begin(a: &Accounts) -> Result<(String, String), String> {
    let t = lastfm(a, "auth.getToken", &[])?["token"].as_str().ok_or("Last.fm gave no token")?.to_string();
    Ok((t.clone(), format!("https://www.last.fm/api/auth/?api_key={}&token={t}", crate::encode(a.lastfm_key.trim()))))
}
/// Step two, after approval: (session key, user name).
pub fn lastfm_finish(a: &Accounts, token: &str) -> Result<(String, String), String> {
    let v = lastfm(a, "auth.getSession", &[("token", token.into())])?;
    Ok((v["session"]["key"].as_str().ok_or("Last.fm gave no session")?.into(), v["session"]["name"].as_str().unwrap_or("").into()))
}
pub fn lb_check(token: &str) -> Result<String, String> {
    let v: Value = agent(15).get("https://api.listenbrainz.org/1/validate-token").set("Authorization", &format!("Token {}", token.trim())).call().map_err(plain)?.into_json().map_err(|e| e.to_string())?;
    if v["valid"] == true { Ok(v["user_name"].as_str().unwrap_or("").into()) } else { Err("ListenBrainz does not know that token".into()) }
}
fn listenbrainz(a: &Accounts, kind: &str, h: &[Heard]) -> Result<(), String> {
    let body = json!({ "listen_type": kind, "payload": h.iter().map(|h| { let mut p = json!({ "track_metadata": { "artist_name": h.artist, "track_name": h.title, "release_name": h.album, "additional_info": { "media_player": "Aural Overdrive", "duration_ms": h.secs * 1000 } } }); if kind != "playing_now" { p["listened_at"] = h.at.into(); } p }).collect::<Vec<_>>() });
    agent(15).post("https://api.listenbrainz.org/1/submit-listens").set("Authorization", &format!("Token {}", a.lb_token.trim())).send_json(body).map(|_| ()).map_err(plain)
}
fn fields(h: &Heard, i: Option<usize>) -> Vec<(String, String)> {
    let k = |n: &str| match i { Some(i) => format!("{n}[{i}]"), None => n.to_string() };
    let mut v = vec![(k("artist"), h.artist.clone()), (k("track"), h.title.clone()), (k("album"), h.album.clone()), (k("albumArtist"), h.album_artist.clone()), (k("duration"), h.secs.to_string())];
    if h.no > 0 { v.push((k("trackNumber"), h.no.to_string())); }
    if i.is_some() { v.push((k("timestamp"), h.at.to_string())); }
    v
}
pub fn now_playing(a: &Accounts, h: &Heard) {
    if a.lastfm_on && !a.lastfm_session.is_empty() { let f = fields(h, None); let _ = lastfm(a, "track.updateNowPlaying", &f.iter().map(|(k, v)| (k.as_str(), v.clone())).collect::<Vec<_>>()); }
    if a.lb_on && !a.lb_token.is_empty() { let _ = listenbrainz(a, "playing_now", std::slice::from_ref(h)); }
}
/// Send everything that is waiting. Whatever fails stays in the list for next time.
pub fn send(a: &Accounts, last: &mut Vec<Heard>, lb: &mut Vec<Heard>) -> Result<(), String> {
    let mut bad = Ok(());
    if a.lastfm_on && !a.lastfm_session.is_empty() { while !last.is_empty() { let n = last.len().min(50); let f: Vec<_> = last[..n].iter().enumerate().flat_map(|(i, h)| fields(h, Some(i))).collect(); match lastfm(a, "track.scrobble", &f.iter().map(|(k, v)| (k.as_str(), v.clone())).collect::<Vec<_>>()) { Ok(_) => { last.drain(..n); } Err(e) => { bad = Err(e); break; } } } }
    if a.lb_on && !a.lb_token.is_empty() { while !lb.is_empty() { let n = lb.len().min(100); match listenbrainz(a, "import", &lb[..n]) { Ok(_) => { lb.drain(..n); } Err(e) => { bad = Err(e); break; } } } }
    bad
}
/// Last.fm's own rule: longer than 30 seconds, and half of it or four minutes heard.
pub fn counts(secs: f64, heard: f64) -> bool { secs > 30.0 && heard >= (secs / 2.0).min(240.0) }

#[cfg(test)]
mod tests {
    #[test]
    fn signature_and_rule() {
        let p = [("api_key", "k"), ("method", "auth.getToken")].into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        assert_eq!(super::sign(&p, "s"), crate::md5("api_keykmethodauth.getTokens"));
        assert_eq!(crate::md5("abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert!(super::counts(200.0, 100.0) && !super::counts(200.0, 99.0) && super::counts(1000.0, 240.0) && !super::counts(20.0, 20.0));
    }
}
