//! The audio engine. Knows nothing about UI, libraries or queues.
//!
//! ```text
//! decoder ─► (gain · SRC, only if needed) ─► Ring ─► Renderer (realtime) ─► WASAPI / CoreAudio
//!                                             └────► scope(): visualizers read the same samples
//! ```
mod engine;
pub mod output;
pub mod render;
pub mod ring;
pub mod room;
pub mod signal;
pub mod source;

#[cfg(target_os = "macos")]
pub use engine::Feed;
pub use engine::{Engine, EngineConfig, Event, Normalization, Now, PlayState, ReplayGain, Status, TrackSpec};
pub use output::{DeviceInfo, OutputInfo, OutputMode};
pub use render::DspSettings;
pub use signal::{SignalPath, Verdict};
pub use room::{Head, Space};
pub use source::SourceInfo;

/// Nanoseconds since the first call: one monotonic clock for the audio and UI threads.
pub fn clock_ns() -> u64 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}
