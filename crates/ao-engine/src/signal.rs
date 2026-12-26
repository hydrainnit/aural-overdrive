//! An honest description of what happens to the audio between file and device.
use crate::{engine::Normalization, output::{OutputInfo, OutputMode}, render::DspSettings, source::SourceInfo};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Samples reach the driver unchanged and nothing else can mix in.
    BitPerfect,
    /// AO changes nothing, but the operating system's mixer sits in between.
    Untouched,
    /// Something changes the samples. `changes` says what.
    Processed,
}

#[derive(Clone, Debug)]
pub struct SignalPath { pub source: SourceInfo, pub output: OutputInfo, pub verdict: Verdict, pub changes: Vec<String>, pub notes: Vec<String> }

pub fn describe(src: &SourceInfo, out: &OutputInfo, dsp: &DspSettings, volume: f32, norm: Normalization, gain_db: f64, room: &[String]) -> SignalPath {
    let mut changes = Vec::new();
    let mut notes = Vec::new();
    changes.extend(room.iter().cloned());
    if src.dsd_rate.is_some() && !src.dop { changes.push(format!("DSD converted to PCM {}", khz(src.rate))); }
    if src.rate != out.rate { changes.push(format!("Resampled {} → {}", khz(src.rate), khz(out.rate))); }
    if !src.dop {
        if norm != Normalization::Off && gain_db.abs() > 0.005 { changes.push(format!("Loudness {gain_db:+.1} dB")); }
        if dsp.eq_active() { changes.push(format!("Equalizer, {} bands", dsp.bands[..dsp.band_count].iter().filter(|b| !b.is_neutral()).count())); }
        if dsp.preamp_db.abs() > 1e-6 && dsp.eq_active() { changes.push(format!("Preamp {:+.1} dB", dsp.preamp_db)); }
        if dsp.crossfeed > 0.0 { changes.push(format!("Crossfeed {:.0} %", dsp.crossfeed * 100.0)); }
        if volume < 0.99999 { changes.push(if volume <= 0.0 { "Muted".into() } else { format!("Software volume {:.1} dB", 20.0 * volume.log10()) }); }
        if src.bits > out.bits && !src.lossy { changes.push(format!("{}-bit source, {}-bit output", src.bits, out.bits)); }
        else if src.bits > 24 && src.bits <= 32 && !src.float && !src.lossy { changes.push("32-bit source carried at 24-bit precision".into()); }
    }
    if src.lossy { notes.push(format!("{} is a lossy source", src.codec)); }
    if let Some(n) = &out.note { notes.push(n.clone()); }
    let verdict = if !changes.is_empty() { Verdict::Processed } else if out.mode == OutputMode::Exclusive { Verdict::BitPerfect } else { Verdict::Untouched };
    if out.mode != OutputMode::Exclusive { notes.push("Shared with other apps through the system mixer".into()); }
    SignalPath { source: src.clone(), output: out.clone(), verdict, changes, notes }
}

pub fn khz(rate: u32) -> String {
    if rate % 1000 == 0 { format!("{} kHz", rate / 1000) } else { format!("{} kHz", (rate as f64 / 1000.0 * 1000.0).round() / 1000.0) }
}
