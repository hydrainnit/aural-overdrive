//! A real-time clock with no device behind it, for UI tests and screenshots.
use super::*;
use std::{sync::{atomic::{AtomicBool, Ordering::*}, Arc}, thread::JoinHandle, time::{Duration, Instant}};
pub struct Silent;
struct S { info: OutputInfo, run: Arc<AtomicBool>, j: Option<JoinHandle<()>> }
impl Stream for S { fn info(&self) -> &OutputInfo { &self.info } fn alive(&self) -> bool { true } }
impl Drop for S { fn drop(&mut self) { self.run.store(false, Release); if let Some(j) = self.j.take() { let _ = j.join(); } } }
impl Backend for Silent {
    fn devices(&self) -> Vec<DeviceInfo> { vec![DeviceInfo { id: "silent".into(), name: "Silent test output".into(), is_default: true, rates: vec![], kind: "Virtual".into(), channels: std::env::var("AO_SILENT_CH").ok().and_then(|x| x.parse().ok()).unwrap_or(2) }] }
    fn default_id(&self) -> Option<String> { Some("silent".into()) }
    fn open(&self, req: &Request, mut r: Renderer) -> Result<Box<dyn Stream>, String> {
        r.configure(req.rate, 24);
        let run = Arc::new(AtomicBool::new(true));
        let (go, rate) = (run.clone(), req.rate as f64);
        let ch = r.channels();
        let j = std::thread::spawn(move || {
            let (mut b, t, mut n) = (vec![0f32; 512 * ch], Instant::now(), 0f64);
            while go.load(Acquire) { while n < t.elapsed().as_secs_f64() * rate { r.render(&mut b); n += 512.0; } std::thread::sleep(Duration::from_millis(3)); }
        });
        Ok(Box::new(S { info: OutputInfo { device_id: "silent".into(), device: "Silent test output".into(), rate: req.rate, bits: 24, mode: req.mode, channels: ch as u32, latency_frames: 512, note: None }, run, j: Some(j) }))
    }
}
