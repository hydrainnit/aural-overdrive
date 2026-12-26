//! Plays files on the real output at volume 0 and reports what the device did.
//! cargo run -p ao-engine --example device -- <shared|match|exclusive> <file>...
use ao_engine::*;
use std::time::Duration;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = match a[0].as_str() { "shared" => OutputMode::Shared, "match" => OutputMode::MatchRate, _ => OutputMode::Exclusive };
    let e = Engine::new(EngineConfig { device: None, mode, normalization: Normalization::Off, ..Default::default() });
    e.set_volume(0.0);
    for (i, f) in a[1..].iter().enumerate() {
        e.play(TrackSpec { token: i as u64 + 1, path: f.into(), gain: Default::default() }, 20.0);
        std::thread::sleep(Duration::from_millis(1200));
        let n0 = e.now(); let t = std::time::Instant::now();
        std::thread::sleep(Duration::from_millis(2500));
        let n = e.now();
        let p = e.status().path;
        println!("{} | {:?} ran {:.3}s in {:.3}s, underruns {}", f.rsplit('/').next().unwrap(), n.state, n.secs - n0.secs, t.elapsed().as_secs_f64(), e.underruns());
        if let Some(p) = p { println!("   {:?} {}-bit {} Hz -> {:?} {}-bit {} Hz {:?}  latency {}  changes {:?} notes {:?}", p.source.codec, p.source.bits, p.source.rate, p.output.device, p.output.bits, p.output.rate, p.output.mode, p.output.latency_frames, p.changes, p.notes); }
        e.pause(); std::thread::sleep(Duration::from_millis(250)); let q = e.now().secs; std::thread::sleep(Duration::from_millis(250));
        println!("   pause holds: {}", (e.now().secs - q).abs() < 0.001); e.resume();
    }
    while let Ok(x) = e.events.try_recv() { println!("   event {x:?}"); }
}
