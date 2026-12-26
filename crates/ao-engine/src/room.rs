//! What happens between a decoded file and the ring when more than two plain channels are involved:
//! upmixing, routing to the speakers that exist, folding down, and rendering for headphones.
use ao_dsp::spatial::{self, Binaural, Speaker, Upmix};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Head { /** AO's own head model, by head radius in metres */ Model(f32), /** measured responses in a SOFA file */ Sofa(PathBuf) }
#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    /// Render the speakers of a virtual room for headphones.
    pub headphones: bool,
    /// Spread stereo to 6 or 8 channels first; 0 leaves it alone.
    pub upmix: u8,
    /// Send separate channels to a device that has them.
    pub direct: bool,
    /// Speakers present: 0 = whatever the device or file says, otherwise 2, 4, 6, 8, 10 (5.1.2 or 7.1.2) or 12.
    pub speakers: u8,
    pub room: f32, pub distance: f32, /** half the angle between the front pair */ pub front: f32,
    /// How much of the bass channel to keep when there is no subwoofer for it.
    pub lfe: f32,
    pub no_sub: bool,
    pub head: Head,
}
impl Default for Space { fn default() -> Self { Space { headphones: false, upmix: 0, direct: true, speakers: 0, room: 0.35, distance: 2.0, front: 30.0, lfe: 0.0, no_sub: false, head: Head::Model(0.0875) } } }

fn angle(a: &Speaker, b: &Speaker) -> f32 {
    let v = |s: &Speaker| { let (a, e) = (s.az.to_radians(), s.el.to_radians()); [e.cos() * a.sin(), e.cos() * a.cos(), e.sin()] };
    let (p, q) = (v(a), v(b));
    (p[0] * q[0] + p[1] * q[1] + p[2] * q[2]).clamp(-1.0, 1.0).acos().to_degrees()
}
/// Gains from one speaker set to another, `[to][from]`. A missing speaker goes to its neighbours.
pub fn route(from: usize, to: usize, lfe: f32, no_sub: bool) -> Vec<Vec<f32>> {
    let (a, b) = (spatial::layout(from), spatial::layout(to));
    let mut m = vec![vec![0f32; a.len()]; b.len()];
    for (i, (n, s)) in a.iter().enumerate() {
        if *n == "LFE" {
            match b.iter().position(|x| x.0 == "LFE") { Some(j) if !no_sub => m[j][i] = 1.0, _ => for j in 0..b.len().min(2) { m[j][i] = lfe * if b.len() > 1 { 0.7071 } else { 1.0 }; } }
            continue;
        }
        if let Some(j) = b.iter().position(|x| x.0 == *n) { m[j][i] = 1.0; continue; }
        let mut near: Vec<(f32, usize)> = b.iter().enumerate().filter(|(_, x)| x.0 != "LFE").map(|(j, x)| (angle(s, &x.1), j)).collect();
        near.sort_by(|x, y| x.0.total_cmp(&y.0));
        match (near.first(), near.get(1)) {
            (Some(p), Some(q)) if q.0 - p.0 < 25.0 => { let t = p.0 / (p.0 + q.0).max(1e-3) * std::f32::consts::FRAC_PI_2; m[p.1][i] = t.cos(); m[q.1][i] = t.sin(); }
            (Some(p), _) => m[p.1][i] = 1.0, _ => {}
        }
    }
    // Loud in every channel at once must still fit.
    let top = m.iter().map(|r| r.iter().map(|x| x.abs()).sum::<f32>()).fold(1.0, f32::max);
    if top > 1.0 { for r in &mut m { for x in r { *x /= top; } } }
    m
}

pub struct Room { pub from: usize, pub out: usize, rate: u32, cfg: Space, up: Option<Upmix>, bin: Option<Binaural>, mat: Option<Vec<Vec<f32>>>, fold: Vec<Vec<f32>>, tmp: Vec<f32>, tmp2: Vec<f32>, pub says: Vec<String>, pub note: Option<String> }

/// How many channels should go to the device for this source.
pub fn width(from: usize, dev: usize, c: &Space) -> usize {
    let w = if from == 2 && c.upmix > 0 { c.upmix as usize } else { from };
    if c.headphones || !c.direct || dev <= 2 || w <= 2 { return 2; }
    let want = if c.speakers > 2 { c.speakers as usize } else { dev };
    let want = if want == spatial::FIVE_ONE_TWO { 8 } else { want }.min(dev);
    [12, 10, 8, 6, 4].into_iter().find(|n| *n <= want).unwrap_or(2)
}
type Sofa = std::sync::Arc<sofar::reader::Sofar>;
fn sofa(p: &PathBuf, rate: u32) -> Result<Sofa, String> {
    // Opening a large set takes a moment; keep the last one.
    static LAST: parking_lot::Mutex<Option<(PathBuf, u32, Sofa)>> = parking_lot::Mutex::new(None);
    let mut l = LAST.lock();
    if let Some((q, r, s)) = &*l { if q == p && *r == rate { return Ok(s.clone()); } }
    let s = std::sync::Arc::new(sofar::reader::OpenOptions::new().sample_rate(rate as f32).open(p).map_err(|e| e.to_string())?);
    *l = Some((p.clone(), rate, s.clone()));
    Ok(s)
}
/// Can this file be used as a set of head responses?
pub fn check_sofa(p: &PathBuf) -> Result<(), String> { sofa(p, 48000).and_then(|s| if s.filter_len() < 16 { Err("The file holds no head responses".into()) } else { Ok(()) }) }

impl Room {
    pub fn matches(&self, from: usize, out: usize, rate: u32, cfg: &Space) -> bool { self.from == from && self.out == out && self.rate == rate && self.cfg == *cfg }
    pub fn new(from: usize, out: usize, rate: u32, cfg: &Space) -> Room {
        let (mut says, mut note) = (Vec::new(), None);
        let up = (from == 2 && cfg.upmix > 0).then(|| Upmix::new(cfg.upmix as usize, rate));
        let w = up.as_ref().map(|u| u.channels()).unwrap_or(from);
        if up.is_some() { says.push(format!("Stereo spread to {}", spatial::layout_name(w))); }
        let fold = route(w, 2, cfg.lfe, true);
        let (mut bin, mut mat) = (None, None);
        if cfg.headphones {
            // Fewer speakers than the file has channels: route to the chosen set first.
            let set = if cfg.speakers > 2 && w > 2 { cfg.speakers as usize } else { w };
            if set != w { mat = Some(route(w, set, cfg.lfe, false)); }
            let mut sp = spatial::layout(set);
            for (n, s) in sp.iter_mut() { s.dist = cfg.distance; if *n == "FL" { s.az = -cfg.front; } if *n == "FR" { s.az = cfg.front; } }
            let lfe = sp.iter().position(|x| x.0 == "LFE").map(|i| (i, cfg.lfe));
            let pos: Vec<Speaker> = sp.iter().map(|x| x.1).collect();
            let radius = if let Head::Model(r) = cfg.head { r as f64 } else { 0.0875 };
            let own = move |a: f64, e: f64| spatial::model(a, e, rate as f64, radius);
            let file = match &cfg.head { Head::Sofa(p) => match sofa(p, rate) { Ok(s) => Some(s), Err(e) => { note = Some(format!("Head profile not usable, using AO's own: {e}")); None } }, _ => None };
            bin = Some(match file {
                Some(s) => {
                    let f = move |a: f64, e: f64| {
                        let (az, el) = (a.to_radians(), e.to_radians());
                        let mut f = s.new_filter();
                        s.filter((el.cos() * az.cos()) as f32, (-el.cos() * az.sin()) as f32, el.sin() as f32, &mut f);
                        let shift = |h: &[f32], d: f32| { let d = (d.max(0.0) * rate as f32).round() as usize; let mut v = vec![0f64; h.len() + d]; for (i, x) in h.iter().enumerate() { v[i + d] = *x as f64; } v };
                        (shift(&f.left, f.ldelay), shift(&f.right, f.rdelay))
                    };
                    Binaural::new(&pos, lfe, rate, cfg.room, &f)
                }
                None => Binaural::new(&pos, lfe, rate, cfg.room, &own),
            });
            says.push(format!("{} speakers rendered for headphones", spatial::layout_name(set)));
        } else if out > 2 {
            let to = if out == 8 && cfg.speakers as usize == spatial::FIVE_ONE_TWO { spatial::FIVE_ONE_TWO } else { out };
            let m = route(w, to, cfg.lfe, cfg.no_sub);
            let same = w == out && m.iter().enumerate().all(|(j, r)| r.iter().enumerate().all(|(i, g)| *g == (i == j) as u8 as f32));
            if !same { mat = Some(m); says.push(format!("{} sent to {}", spatial::layout_name(w), spatial::layout_name(to))); }
        } else if w > 2 { says.push(format!("{} folded to stereo", spatial::layout_name(w))); }
        Room { from, out, rate, cfg: cfg.clone(), up, bin, mat, fold, tmp: vec![], tmp2: vec![], says, note }
    }
    /// Plain stereo in and out, nothing to do.
    pub fn idle(&self) -> bool { self.from == 2 && self.out == 2 && self.up.is_none() && self.bin.is_none() }
    /// `wide` receives every device channel when there are more than two; `out` always gets a stereo picture.
    pub fn process(&mut self, x: &[f32], out: &mut Vec<f32>, wide: &mut Vec<f32>) {
        fn mix(m: &[Vec<f32>], x: &[f32], out: &mut Vec<f32>) { if let Some(w) = m.first().map(|r| r.len()) { for f in x.chunks_exact(w) { for r in m { out.push(r.iter().zip(f).map(|(g, s)| g * s).sum()); } } } }
        let mut a = std::mem::take(&mut self.tmp);
        a.clear();
        let mut src = x;
        if let Some(u) = &mut self.up { u.process(x, &mut a); src = &a; }
        if let Some(b) = &mut self.bin {
            if let Some(m) = &self.mat { self.tmp2.clear(); mix(m, src, &mut self.tmp2); src = &self.tmp2; }
            b.process(src, out);
        } else {
            mix(&self.fold, src, out);
            if self.out > 2 { match &self.mat { Some(m) => mix(m, src, wide), None => wide.extend_from_slice(src) } }
        }
        self.tmp = a;
    }
    pub fn flush(&mut self, out: &mut Vec<f32>) { if let Some(b) = &mut self.bin { b.flush(out); } }
    pub fn pending(&self) -> u64 { self.bin.as_ref().map(|b| b.pending() as u64).unwrap_or(0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routing_keeps_what_exists_and_shares_the_rest() {
        for n in [2usize, 6, 8, 12] { let m = route(n, n, 0.0, false); assert!(m.iter().enumerate().all(|(j, r)| r.iter().enumerate().all(|(i, g)| *g == (i == j) as u8 as f32)), "{n}"); }
        let m = route(6, 2, 0.0, true);
        assert!((m[0][2] - m[1][2]).abs() < 1e-6 && m[0][2] > 0.2 && m[0][5] < 1e-6 && m[0][3] == 0.0);
        assert!(route(6, 2, 0.5, true)[0][3] > 0.1);
        // No channel of any layout is lost on the way to any other, except bass without a subwoofer.
        for a in [3usize, 4, 5, 6, 7, 8, 10, 12] { for b in [2usize, 4, 6, 8, 10, 12, 52] { let m = route(a, b, 0.0, false); for (i, (n, _)) in spatial::layout(a).iter().enumerate() { assert!(*n == "LFE" || m.iter().any(|r| r[i] > 0.1), "{a} {b} {n}"); } } }
    }
    #[test]
    fn headphone_room_keeps_length() {
        let c = Space { headphones: true, upmix: 6, ..Default::default() };
        let mut r = Room::new(2, 2, 44100, &c);
        let (mut o, mut w) = (vec![], vec![]);
        for _ in 0..10 { r.process(&vec![0.25; 1000], &mut o, &mut w); }
        r.flush(&mut o);
        assert_eq!((o.len(), w.len()), (10000, 0));
        assert!(o[8000..].iter().all(|x| x.is_finite() && x.abs() < 2.0));
    }
}
