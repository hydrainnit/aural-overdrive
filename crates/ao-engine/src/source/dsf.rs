//! Sony DSF: DSD in 4096-byte blocks per channel, least-significant bit first.
use super::{dop_sample, Source, SourceInfo};
use ao_dsp::dsd::DsdDecimator;
use std::{fs::File, io::{BufReader, Read, Seek, SeekFrom}, path::Path};

pub struct Dsf { f: BufReader<File>, data: u64, block: usize, ch: usize, bytes_per_ch: u64, pos: u64, info: SourceInfo, dec: Vec<DsdDecimator>, decim: usize, raw: Vec<u8>, phase: bool, warm: usize }

impl Dsf {
    pub fn open(path: &Path, dop: bool) -> Result<Self, String> {
        let mut f = BufReader::with_capacity(1 << 17, File::open(path).map_err(|e| e.to_string())?);
        let mut h = [0u8; 92];
        f.read_exact(&mut h).map_err(|e| e.to_string())?;
        if &h[0..4] != b"DSD " || &h[28..32] != b"fmt " || &h[80..84] != b"data" { return Err("not a DSF file".into()); }
        let u32at = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
        let (ch, rate, bps, block) = (u32at(52) as usize, u32at(56), u32at(60), u32at(72) as usize);
        let samples = u64::from_le_bytes(h[64..72].try_into().unwrap());
        if !(1..=6).contains(&ch) || bps != 1 || block == 0 || block > 1 << 20 || !(2_000_000..=25_000_000).contains(&rate) { return Err("unsupported DSF layout".into()); }
        let dop = dop && ch == 2;
        // DoP carries 16 DSD bits per frame. Otherwise convert to 88.2/96 kHz PCM.
        let decim = if dop { 16 } else { (rate as usize / 88_200).next_power_of_two().max(8) };
        let info = SourceInfo { codec: format!("DSD{}", (rate as f64 / 44100.0).round()), rate: rate / decim as u32, bits: if dop { 24 } else { 1 }, channels: ch as u32,
            frames: samples / decim as u64, lossy: false, float: false, dsd_rate: Some(rate), dop };
        let dec = (0..ch).map(|_| DsdDecimator::new(decim)).collect();
        Ok(Dsf { f, data: 92, block, ch, bytes_per_ch: samples / 8, pos: 0, info, dec, decim, raw: vec![0; block * ch], phase: false, warm: 0 })
    }
}
impl Source for Dsf {
    fn info(&self) -> &SourceInfo { &self.info }
    fn next(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        if self.pos >= self.bytes_per_ch { return Ok(false); }
        let (blk, off) = (self.pos / self.block as u64, (self.pos % self.block as u64) as usize);
        self.f.seek(SeekFrom::Start(self.data + blk * (self.block * self.ch) as u64)).map_err(|e| e.to_string())?;
        if self.f.read_exact(&mut self.raw).is_err() { return Ok(false); }
        let n = (self.block - off).min((self.bytes_per_ch - self.pos) as usize);
        self.pos += n as u64;
        let ch = |c: usize| &self.raw[c * self.block + off..c * self.block + off + n];
        if self.info.dop {
            for (l, r) in ch(0).chunks_exact(2).zip(ch(1).chunks_exact(2)) {
                self.phase = !self.phase;
                out.push(dop_sample(self.phase, l[0].reverse_bits(), l[1].reverse_bits()));
                out.push(dop_sample(self.phase, r[0].reverse_bits(), r[1].reverse_bits()));
            }
        } else {
            let mut frame = [0f32; 6];
            for i in 0..n {
                let mut got = false;
                for c in 0..self.ch {
                    let b = self.raw[c * self.block + off + i].reverse_bits();
                    if let Some(s) = self.dec[c].push(b) { frame[c] = s as f32; got = true; }
                }
                if got { if self.warm > 0 { self.warm -= 1; } else { out.extend_from_slice(&super::fold(&frame[..self.ch])); } }
            }
        }
        Ok(true)
    }
    fn seek(&mut self, frame: u64) -> Result<(), String> {
        let step = (self.decim / 8) as u64;
        // Start early so the filter has settled before the first audible sample.
        let pre = if self.info.dop { 0 } else { frame.min(48) };
        self.pos = ((frame - pre) * step).min(self.bytes_per_ch) & !1;
        self.warm = pre as usize;
        for d in &mut self.dec { *d = DsdDecimator::new(self.decim); }
        Ok(())
    }
}
