//! Output backends. Each one owns its device thread and pulls from a `Renderer`.
use crate::render::Renderer;
#[cfg(target_os = "macos")]
mod coreaudio;
#[cfg(windows)]
mod wasapi;
pub mod silent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputMode {
    /// Through the system mixer at whatever rate it runs.
    Shared,
    /// System mixer, with the device switched to each track's rate (macOS only).
    MatchRate,
    /// The device belongs to AO alone, at the track's own rate and depth.
    Exclusive,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo { pub id: String, pub name: String, pub is_default: bool, pub rates: Vec<u32>, pub kind: String, pub channels: u32 }

#[derive(Clone, Debug)]
pub struct OutputInfo { pub device_id: String, pub device: String, pub rate: u32, pub bits: u32, pub mode: OutputMode, pub channels: u32, pub latency_frames: u32, pub note: Option<String> }

pub struct Request { pub device: Option<String>, pub rate: u32, pub mode: OutputMode }

pub trait Stream: Send {
    fn info(&self) -> &OutputInfo;
    /// False once the device has gone away or been taken by something else.
    fn alive(&self) -> bool;
}
pub trait Backend: Send {
    fn devices(&self) -> Vec<DeviceInfo>;
    fn default_id(&self) -> Option<String>;
    /// The stream may run at a different rate from the one requested: check `info().rate`.
    fn open(&self, req: &Request, r: Renderer) -> Result<Box<dyn Stream>, String>;
    fn can_match_rate(&self) -> bool { cfg!(target_os = "macos") }
}

pub fn system() -> Box<dyn Backend> {
    #[cfg(target_os = "macos")]
    { Box::new(coreaudio::CoreAudio) }
    #[cfg(windows)]
    { Box::new(wasapi::Wasapi) }
    #[cfg(not(any(windows, target_os = "macos")))]
    { compile_error!("Aural Overdrive has output backends for Windows and macOS only") }
}

/// Rates to try when the device refuses `want`: same family first, highest first.
#[allow(dead_code)]
pub(crate) fn fallback_rates(want: u32) -> Vec<u32> {
    let mut v: Vec<u32> = [768000, 705600, 384000, 352800, 192000, 176400, 96000, 88200, 48000, 44100].into_iter().filter(|r| *r != want).collect();
    v.sort_by_key(|&r| (r % 11025 != want % 11025 || r > want, std::cmp::Reverse(if r <= want { r } else { 0 }), r));
    v.insert(0, want);
    v
}
