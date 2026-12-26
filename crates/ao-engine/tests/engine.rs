//! End-to-end: real files through the real engine into a capturing device.
use ao_engine::{output::*, render::Renderer, *};
use std::{path::{Path, PathBuf}, process::Command, sync::{atomic::{AtomicBool, Ordering::*}, Arc, Mutex}, time::{Duration, Instant}};

type Tape = Arc<Mutex<Vec<f32>>>;
struct Fake { tape: Tape, fixed: Option<u32>, opens: Arc<Mutex<Vec<u32>>>, ch: u32 }
struct FakeStream { info: OutputInfo, run: Arc<AtomicBool>, j: Option<std::thread::JoinHandle<()>> }
impl Stream for FakeStream { fn info(&self) -> &OutputInfo { &self.info } fn alive(&self) -> bool { true } }
impl Drop for FakeStream { fn drop(&mut self) { self.run.store(false, Release); self.j.take().unwrap().join().unwrap(); } }
impl Backend for Fake {
    fn devices(&self) -> Vec<DeviceInfo> { vec![DeviceInfo { id: "fake".into(), name: "Fake".into(), is_default: true, rates: vec![], kind: String::new(), channels: self.ch }] }
    fn default_id(&self) -> Option<String> { Some("fake".into()) }
    fn open(&self, req: &Request, mut r: Renderer) -> Result<Box<dyn Stream>, String> {
        let rate = self.fixed.unwrap_or(req.rate);
        self.opens.lock().unwrap().push(rate);
        r.configure(rate, 24);
        let (run, tape) = (Arc::new(AtomicBool::new(true)), self.tape.clone());
        let go = run.clone();
        let j = std::thread::spawn(move || {
            let mut b = vec![0f32; 512 * r.channels()];
            // About 25x real time.
            while go.load(Acquire) { r.render(&mut b); tape.lock().unwrap().extend_from_slice(&b); std::thread::sleep(Duration::from_micros(300)); }
        });
        Ok(Box::new(FakeStream { info: OutputInfo { device_id: "fake".into(), device: "Fake".into(), rate, bits: 24, mode: req.mode, channels: 2, latency_frames: 0, note: None }, run, j: Some(j) }))
    }
}
fn rig(mode: OutputMode, fixed: Option<u32>) -> (Engine, Tape, Arc<Mutex<Vec<u32>>>) {
    let (tape, opens) = (Tape::default(), Arc::new(Mutex::new(vec![])));
    (Engine::with_backend(EngineConfig { mode, ..Default::default() }, Box::new(Fake { tape: tape.clone(), fixed, opens: opens.clone(), ch: 2 })), tape, opens)
}
fn surround(space: Space, ch: u32) -> (Engine, Tape) { let t = Tape::default(); (Engine::with_backend(EngineConfig { mode: OutputMode::Exclusive, space, ..Default::default() }, Box::new(Fake { tape: t.clone(), fixed: None, opens: Default::default(), ch })), t) }
fn power(t: &[f32], ch: usize) -> Vec<f32> { (0..ch).map(|c| t.iter().skip(c).step_by(ch).map(|x| x * x).sum()).collect() }
#[test]
fn speaker_test_reaches_only_its_speaker() {
    let (e, t) = surround(Space::default(), 8);
    e.play(spec(1, Path::new("ao:speaker/4/8")), 0.0);
    until_finished(&e);
    let p = power(&t.lock().unwrap(), 8);
    assert!(p[4] > 1.0 && p.iter().enumerate().all(|(i, x)| i == 4 || *x == 0.0), "{p:?}");
    assert_eq!(e.status().path.map(|p| p.verdict), Some(Verdict::BitPerfect));
}
#[test]
fn surround_folds_and_renders_for_headphones() {
    for headphones in [false, true] {
        let (e, t) = surround(Space { headphones, ..Default::default() }, 2);
        e.play(spec(1, Path::new("ao:speaker/5/6")), 0.0);
        e.set_next(Some(spec(2, Path::new("ao:speaker/4/6"))));
        assert_eq!(until_finished(&e), [1, 2]);
        let t = t.lock().unwrap();
        // How much silence surrounds the two tones depends on how busy the computer is, so halve only the sound.
        let (from, to) = (t.iter().position(|x| x.abs() > 1e-4).unwrap() / 2 * 2, t.iter().rposition(|x| x.abs() > 1e-4).unwrap() / 2 * 2 + 2);
        let t = &t[from..to];
        let p = power(t, 2);
        let (a, b) = (power(&t[..t.len() / 4 * 2], 2), power(&t[t.len() / 4 * 2..], 2));
        assert!(a[1] > a[0] * 1.5 && b[0] > b[1] * 1.5, "{headphones} {p:?} {a:?} {b:?}");
        assert_eq!(e.status().path.unwrap().verdict, Verdict::Processed);
    }
}
#[test]
fn long_pause_fade_can_be_interrupted() {
    let (e, _, _) = rig(OutputMode::Shared, None);
    e.configure(EngineConfig { mode: OutputMode::Shared, fade_ms: 900, ..Default::default() });
    e.play(spec(1, Path::new("ao:tick")), 0.0);
    std::thread::sleep(Duration::from_millis(80));
    e.pause(); e.resume();
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(e.now().state, PlayState::Playing);
}
fn dir() -> PathBuf { let d = std::env::temp_dir().join(format!("ao-test-{}-{:?}", std::process::id(), std::thread::current().id())); std::fs::create_dir_all(&d).unwrap(); d }
/// A deterministic 24-bit WAV; returns the samples as the exact floats a perfect path must output.
fn wav(p: &Path, rate: u32, frames: usize, seed: u32) -> Vec<f32> {
    let mut s = seed | 1;
    let v: Vec<i32> = (0..frames * 2).map(|_| { s ^= s << 13; s ^= s >> 17; s ^= s << 5; (s as i32) >> 9 }).collect();
    let mut b = Vec::new();
    let n = (v.len() * 3) as u32;
    b.extend_from_slice(b"RIFF"); b.extend((36 + n).to_le_bytes()); b.extend_from_slice(b"WAVEfmt "); b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes()); b.extend(2u16.to_le_bytes()); b.extend(rate.to_le_bytes()); b.extend((rate * 6).to_le_bytes()); b.extend(6u16.to_le_bytes()); b.extend(24u16.to_le_bytes());
    b.extend_from_slice(b"data"); b.extend(n.to_le_bytes());
    for x in &v { b.extend_from_slice(&x.to_le_bytes()[..3]); }
    std::fs::write(p, b).unwrap();
    v.iter().map(|x| *x as f32 / 8_388_608.0).collect()
}
fn spec(token: u64, p: &Path) -> TrackSpec { TrackSpec { token, path: p.into(), gain: Default::default() } }
fn until_finished(e: &Engine) -> Vec<u64> {
    let (t, mut started) = (Instant::now(), vec![]);
    while t.elapsed() < Duration::from_secs(20) {
        match e.events.recv_timeout(Duration::from_millis(200)) { Ok(Event::Finished) => return started, Ok(Event::Started(x)) => started.push(x), Ok(o) => panic!("{o:?}"), _ => {} }
    }
    panic!("never finished; started {started:?}");
}
fn find(hay: &[f32], needle: &[f32]) -> Option<usize> { (0..hay.len().saturating_sub(needle.len())).step_by(2).find(|&i| hay[i] == needle[0] && hay[i..i + needle.len()] == *needle) }

#[test]
fn gapless_and_bit_exact() {
    let d = dir();
    let (a, b) = (d.join("a.wav"), d.join("b.wav"));
    let (sa, sb) = (wav(&a, 48000, 60_001, 7), wav(&b, 48000, 40_003, 99));
    let (e, tape, opens) = rig(OutputMode::Exclusive, None);
    e.play(spec(1, &a), 0.0);
    e.set_next(Some(spec(2, &b)));
    assert_eq!(until_finished(&e), [1, 2]);
    let t = tape.lock().unwrap();
    // Past the 12 ms start fade, both tracks must appear untouched and back to back.
    let mut want = sa[2000..].to_vec();
    want.extend_from_slice(&sb);
    assert!(find(&t, &want).is_some(), "output differs from the files");
    assert_eq!(*opens.lock().unwrap(), [48000]);
    assert_eq!(e.underruns(), 0);
}
#[test]
fn rate_change_reopens_in_exclusive_and_resamples_in_shared() {
    let d = dir();
    let (a, b) = (d.join("a.wav"), d.join("b.wav"));
    wav(&a, 48000, 30_000, 7);
    let sb = wav(&b, 96000, 30_000, 9);
    let (e, tape, opens) = rig(OutputMode::Exclusive, None);
    e.play(spec(1, &a), 0.0); e.set_next(Some(spec(2, &b)));
    assert_eq!(until_finished(&e), [1, 2]);
    assert_eq!(*opens.lock().unwrap(), [48000, 96000]);
    assert!(find(&tape.lock().unwrap(), &sb[4000..]).is_some());
    let (e, _, opens) = rig(OutputMode::Shared, Some(44100));
    e.play(spec(1, &a), 0.0); e.set_next(Some(spec(2, &b)));
    assert_eq!(until_finished(&e), [1, 2]);
    assert_eq!(*opens.lock().unwrap(), [44100]);
}
#[test]
fn changing_next_after_preroll_replaces_it() {
    let d = dir();
    let (a, b, c) = (d.join("a.wav"), d.join("b.wav"), d.join("c.wav"));
    let sa = wav(&a, 48000, 200_000, 7); wav(&b, 48000, 40_000, 9); let sc = wav(&c, 48000, 40_000, 11);
    let (e, tape, _) = rig(OutputMode::Exclusive, None);
    e.play(spec(1, &a), 0.0); e.set_next(Some(spec(2, &b)));
    std::thread::sleep(Duration::from_millis(40)); // b is in the ring by now
    e.set_next(Some(spec(3, &c)));
    assert_eq!(until_finished(&e), [1, 3]);
    let mut want = sa[sa.len() - 20_000..].to_vec(); want.extend_from_slice(&sc);
    assert!(find(&tape.lock().unwrap(), &want).is_some());
}
#[test]
fn seek_lands_on_the_exact_sample() {
    let d = dir(); let a = d.join("a.wav");
    let sa = wav(&a, 48000, 300_000, 7);
    let (e, tape, _) = rig(OutputMode::Exclusive, None);
    e.cue(spec(1, &a), 0.0);
    e.seek(4.0);
    e.resume();
    until_finished(&e);
    let at = 192_000 * 2;
    let t = tape.lock().unwrap();
    let i = find(&t, &sa[at + 2000..at + 60_000]).expect("not found");
    // The frames before that are the same audio under the fade-in.
    assert!(t[i - 2000].abs() <= sa[at].abs() + 1e-6);
}
#[test]
fn signal_path_is_honest() {
    let d = dir(); let a = d.join("a.wav"); wav(&a, 48000, 480_000, 7);
    let (e, _, _) = rig(OutputMode::Exclusive, None);
    e.play(spec(1, &a), 0.0);
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(e.status().path.unwrap().verdict, Verdict::BitPerfect);
    e.set_volume(0.5);
    let p = e.status().path.unwrap();
    assert_eq!(p.verdict, Verdict::Processed);
    assert_eq!(p.changes, ["Software volume -6.0 dB"]);
}

/// Decode real files and compare every sample with the reference decoder. Set AO_MUSIC to a folder.
#[test]
fn library_matches_ffmpeg() {
    let Ok(root) = std::env::var("AO_MUSIC") else { return };
    let mut files = vec![];
    fn walk(d: &Path, v: &mut Vec<PathBuf>) { for e in std::fs::read_dir(d).unwrap().flatten() { let p = e.path(); if p.is_dir() { walk(&p, v) } else { v.push(p) } } }
    walk(Path::new(&root), &mut files);
    files.sort();
    let skip: usize = std::env::var("AO_SHARD").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let (mut same, mut bad) = (0, vec![]);
    for p in files.iter().skip(skip).step_by(4) {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !["flac", "wav", "m4a"].contains(&ext.as_str()) { continue; }
        let mut s = match source::open(p, false) { Ok(s) => s, Err(e) => { bad.push(format!("{}: {e}", p.display())); continue; } };
        if s.info().lossy || s.info().channels != 2 { println!("skipped {:?} {}", s.info(), p.display()); continue; }
        let mut ours = vec![];
        while ours.len() < 192_000 * 2 * 20 && s.next(&mut ours).unwrap() {}
        let o = Command::new("ffmpeg").args(["-v", "quiet", "-t", "25", "-i"]).arg(p).args(["-map", "0:a:0", "-f", "s32le", "-"]).output().unwrap();
        let n = ours.len().min(o.stdout.len() / 4).min(44100 * 2 * 20);
        let ok = n > 0 && ours[..n].iter().zip(o.stdout.chunks_exact(4)).all(|(a, b)| (*a as f64 * 2147483648.0) as i64 == i32::from_le_bytes(b.try_into().unwrap()) as i64);
        if ok { same += 1 } else { bad.push(format!("{} {:?} n={n}", p.display(), s.info())); }
    }
    println!("shard {skip}: {same} files identical, {} differ", bad.len());
    assert!(bad.is_empty(), "{bad:#?}");
}
