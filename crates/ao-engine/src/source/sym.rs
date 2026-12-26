use super::{fold, Source, SourceInfo};
use std::{fs::File, path::Path};
use symphonia::core::{audio::SampleBuffer, codecs::*, errors::Error, formats::{FormatOptions, FormatReader, SeekMode, SeekTo}, io::MediaSourceStream, meta::MetadataOptions, probe::Hint, sample::SampleFormat};

pub struct Sym { fmt: Box<dyn FormatReader>, dec: Box<dyn Decoder>, track: u32, info: SourceInfo, buf: Option<SampleBuffer<f32>>, skip: u64, left: u64, wide: bool }

impl Sym {
    pub fn open(path: &Path, wide: bool) -> Result<Self, String> { Self::from(Box::new(File::open(path).map_err(|e| e.to_string())?), path.extension().and_then(|e| e.to_str()), wide) }
    pub fn from(src: Box<dyn super::MediaSource>, ext: Option<&str>, wide: bool) -> Result<Self, String> {
        let mut src = src;
        let true_len = aiff_frames(&mut *src);
        let mss = MediaSourceStream::new(src, Default::default());
        let mut hint = Hint::new();
        if let Some(e) = ext { hint.with_extension(e); }
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default()).map_err(|e| e.to_string())?;
        let fmt = probed.format;
        let t = fmt.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some()).ok_or("no audio track")?;
        let (track, p) = (t.id, t.codec_params.clone());
        let mut dec = symphonia::default::get_codecs().make(&p, &DecoderOptions::default()).map_err(|e| e.to_string())?;
        let rate = p.sample_rate.unwrap_or(44100);
        let float = matches!(p.codec, CODEC_TYPE_PCM_F32LE | CODEC_TYPE_PCM_F32BE | CODEC_TYPE_PCM_F64LE | CODEC_TYPE_PCM_F64BE);
        let (codec, lossy) = match p.codec {
            CODEC_TYPE_FLAC => ("FLAC", false), CODEC_TYPE_ALAC => ("ALAC", false), CODEC_TYPE_MP3 => ("MP3", true),
            CODEC_TYPE_AAC => ("AAC", true), CODEC_TYPE_VORBIS => ("VORBIS", true), _ => ("PCM", false),
        };
        let mut fmt = fmt;
        // MP4 files may only reveal channels and depth once a packet is decoded.
        let mut channels = p.channels.map(|c| c.count() as u32).unwrap_or(0);
        let mut bits = p.bits_per_sample.unwrap_or(match p.sample_format { Some(SampleFormat::S24) => 24, Some(SampleFormat::S32 | SampleFormat::F32) => 32, _ => 0 });
        if channels == 0 || (bits == 0 && !lossy) {
            if let Ok(pk) = fmt.next_packet() { if let Ok(b) = dec.decode(&pk) { channels = b.spec().channels.count() as u32; } }
            let _ = fmt.seek(SeekMode::Accurate, SeekTo::TimeStamp { ts: 0, track_id: track });
            dec.reset();
            if bits == 0 {
                // ALAC magic cookie: byte 5 is the bit depth.
                bits = p.extra_data.as_ref().and_then(|d| d.get(5)).map(|&b| b as u32).filter(|b| [16, 20, 24, 32].contains(b)).unwrap_or(16);
            }
        }
        let info = SourceInfo { codec: codec.into(), rate, bits: if lossy { 0 } else { bits }, channels: channels.max(1), frames: true_len.or(p.n_frames).unwrap_or(0), lossy, float, dsd_rate: None, dop: false };
        Ok(Sym { fmt, dec, track, left: if info.frames > 0 { info.frames } else { u64::MAX }, info, buf: None, skip: 0, wide: wide && super::known(channels) })
    }
}

impl Source for Sym {
    fn info(&self) -> &SourceInfo { &self.info }
    fn width(&self) -> usize { if self.wide { self.info.channels as usize } else { 2 } }
    fn next(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        if self.left == 0 { return Ok(false); }
        let mut bad = 0;
        loop {
            let pk = match self.fmt.next_packet() {
                Ok(p) => p,
                Err(Error::IoError(_)) | Err(Error::ResetRequired) => return Ok(false),
                Err(e) => { bad += 1; if bad > 32 { return Err(e.to_string()); } continue; }
            };
            if pk.track_id() != self.track { continue; }
            let d = match self.dec.decode(&pk) {
                Ok(d) => d,
                Err(Error::DecodeError(_)) | Err(Error::IoError(_)) => { bad += 1; if bad > 200 { return Err("too many damaged packets".into()); } continue; }
                Err(e) => return Err(e.to_string()),
            };
            if d.frames() == 0 { continue; }
            let ch = d.spec().channels.count().max(1);
            let need = d.capacity() * ch;
            if self.buf.as_ref().map_or(true, |b| b.capacity() < need) { self.buf = Some(SampleBuffer::new(d.capacity() as u64, *d.spec())); }
            let sb = self.buf.as_mut().unwrap();
            sb.copy_interleaved_ref(d);
            let mut s = sb.samples();
            let drop = (self.skip as usize).min(s.len() / ch);
            self.skip -= drop as u64;
            s = &s[drop * ch..];
            if s.is_empty() { continue; }
            let take = (s.len() / ch).min(self.left as usize);
            self.left -= take as u64;
            s = &s[..take * ch];
            if ch == 2 && !self.wide || self.wide && ch == self.info.channels as usize { out.extend_from_slice(s); } else { for f in s.chunks_exact(ch) { out.extend_from_slice(&fold(f)); } }
            return Ok(true);
        }
    }
    fn seek(&mut self, frame: u64) -> Result<(), String> {
        let frame = if self.info.frames > 0 { frame.min(self.info.frames) } else { frame };
        let to = self.fmt.seek(SeekMode::Accurate, SeekTo::TimeStamp { ts: frame, track_id: self.track }).map_err(|e| e.to_string())?;
        self.dec.reset();
        self.skip = frame.saturating_sub(to.actual_ts);
        self.left = if self.info.frames > 0 { self.info.frames - frame } else { u64::MAX };
        Ok(())
    }
}

/// The length an AIFF file states for itself. Symphonia counts the 8-byte SSND header as sound and would play
/// that much of the next chunk as a click.
fn aiff_frames(r: &mut dyn super::MediaSource) -> Option<u64> {
    use std::io::{SeekFrom};
    let mut go = || -> std::io::Result<Option<u64>> {
        let mut h = [0u8; 12]; r.read_exact(&mut h)?;
        if &h[..4] != b"FORM" || !matches!(&h[8..], b"AIFF" | b"AIFC") { return Ok(None); }
        let mut at = 12u64;
        loop {
            let mut c = [0u8; 14]; r.seek(SeekFrom::Start(at))?; r.read_exact(&mut c)?;
            if &c[..4] == b"COMM" { return Ok(Some(u32::from_be_bytes([c[10], c[11], c[12], c[13]]) as u64)); }
            let l = u32::from_be_bytes([c[4], c[5], c[6], c[7]]) as u64; at += 8 + l + (l & 1);
        }
    };
    let n = go().ok().flatten().filter(|n| *n > 0);
    let _ = r.seek(SeekFrom::Start(0));
    n
}

pub fn packets(path: &Path, f: &mut dyn FnMut(&mut std::collections::hash_map::DefaultHasher, &[u8])) -> Result<u64, String> {
    use std::hash::Hasher;
    let mut src = File::open(path).map_err(|e| e.to_string())?;
    let true_len = aiff_frames(&mut src);
    let mss = MediaSourceStream::new(Box::new(src), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) { hint.with_extension(e); }
    let mut r = symphonia::default::get_probe().format(&hint, mss, &Default::default(), &Default::default()).map_err(|e| e.to_string())?.format;
    let t = r.default_track().or(r.tracks().first()).ok_or("no audio track")?;
    let (id, c) = (t.id, &t.codec_params);
    // The AIFF reader runs on into whatever chunk follows the samples; only the samples count.
    let pcm = matches!(c.codec, CODEC_TYPE_PCM_S16LE | CODEC_TYPE_PCM_S16BE | CODEC_TYPE_PCM_S24LE | CODEC_TYPE_PCM_S24BE | CODEC_TYPE_PCM_S32LE | CODEC_TYPE_PCM_S32BE | CODEC_TYPE_PCM_F32LE | CODEC_TYPE_PCM_F32BE);
    let mut left = match (pcm, true_len.or(c.n_frames), c.channels, c.bits_per_sample) { (true, Some(n), Some(ch), Some(b)) => n as usize * ch.count() * (b as usize).div_ceil(8), _ => usize::MAX };
    let (mut h, mut n) = (Default::default(), 0u64);
    loop {
        match r.next_packet() {
            Ok(p) => if p.track_id() == id { n += 1; let k = p.data.len().min(left); f(&mut h, &p.data[..k]); left -= k; if left == 0 { break; } },
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.to_string()),
        }
    }
    if n == 0 { return Err("no audio found".into()); }
    Ok(h.finish())
}
