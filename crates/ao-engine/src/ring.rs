//! Single-producer single-consumer stereo ring with absolute frame addressing.
//!
//! The producer always leaves `HISTORY` frames behind the read head intact, so any thread can look
//! back at what was just played. That is how visualizers see the exact samples sent to the device
//! without the realtime thread copying anything for them.
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::*};

pub const HISTORY: u64 = 32_768;

/// Every channel for devices with more than two, addressed by the same absolute frames as the stereo ring.
pub struct Wide { buf: Box<[AtomicU32]>, cap: u64, pub ch: usize }
impl Wide {
    pub fn new(ch: usize, frames: usize) -> Self { let cap = frames.next_power_of_two(); Wide { buf: (0..cap * ch).map(|_| AtomicU32::new(0)).collect(), cap: cap as u64, ch } }
    /// Producer only, before the stereo ring's `write` publishes the same frames.
    pub fn write(&self, from: u64, s: &[f32]) { for (i, f) in s.chunks_exact(self.ch).enumerate() { let p = ((from + i as u64) & (self.cap - 1)) as usize * self.ch; for (c, x) in f.iter().enumerate() { self.buf[p + c].store(x.to_bits(), Relaxed); } } }
    pub fn read(&self, from: u64, out: &mut [f32]) { for (i, f) in out.chunks_exact_mut(self.ch).enumerate() { let p = ((from + i as u64) & (self.cap - 1)) as usize * self.ch; for (c, x) in f.iter_mut().enumerate() { *x = f32::from_bits(self.buf[p + c].load(Relaxed)); } } }
}

pub struct Ring { buf: Box<[AtomicU32]>, cap: u64, written: AtomicU64, read: AtomicU64 }

impl Ring {
    pub fn new(frames: usize) -> Self {
        let cap = frames.next_power_of_two();
        Ring { buf: (0..cap * 2).map(|_| AtomicU32::new(0)).collect(), cap: cap as u64, written: AtomicU64::new(0), read: AtomicU64::new(0) }
    }
    #[inline]
    fn at(&self, frame: u64) -> usize { ((frame & (self.cap - 1)) * 2) as usize }
    pub fn written(&self) -> u64 { self.written.load(Acquire) }
    pub fn read_pos(&self) -> u64 { self.read.load(Acquire) }
    pub fn buffered(&self) -> u64 { self.written().saturating_sub(self.read_pos()) }
    pub fn free(&self) -> u64 { (self.cap - HISTORY).saturating_sub(self.buffered()) }

    /// Producer only. The caller checks `free()` first.
    pub fn write(&self, samples: &[f32]) {
        let w = self.written.load(Relaxed);
        for (i, f) in samples.chunks_exact(2).enumerate() {
            let p = self.at(w + i as u64);
            self.buf[p].store(f[0].to_bits(), Relaxed);
            self.buf[p + 1].store(f[1].to_bits(), Relaxed);
        }
        self.written.store(w + (samples.len() / 2) as u64, Release);
    }
    /// Consumer only. Returns frames read.
    pub fn read(&self, out: &mut [f32]) -> usize {
        let r = self.read.load(Relaxed);
        let n = (self.written.load(Acquire).saturating_sub(r) as usize).min(out.len() / 2);
        self.copy(r, &mut out[..n * 2]);
        self.read.store(r + n as u64, Release);
        n
    }
    /// Consumer only: take up to `max` frames without copying them. Returns (first frame, count).
    pub fn claim(&self, max: usize) -> (u64, usize) {
        let r = self.read.load(Relaxed);
        let n = (self.written.load(Acquire).saturating_sub(r) as usize).min(max);
        self.read.store(r + n as u64, Release);
        (r, n)
    }
    fn copy(&self, from: u64, out: &mut [f32]) {
        for (i, f) in out.chunks_exact_mut(2).enumerate() {
            let p = self.at(from + i as u64);
            f[0] = f32::from_bits(self.buf[p].load(Relaxed));
            f[1] = f32::from_bits(self.buf[p + 1].load(Relaxed));
        }
    }
    /// Copy the frames ending at absolute frame `end` (any thread).
    pub fn peek(&self, end: u64, out: &mut [f32]) {
        let n = (out.len() / 2) as u64;
        let end = end.min(self.written());
        if end < n { out.fill(0.0); return; }
        self.copy(end - n, out);
    }
    /// Drop everything unread. Only while the consumer is known to be idle.
    pub fn skip_to_end(&self) { self.read.store(self.written(), Release); }
    /// Producer only: take back frames written from `boundary` on, if the consumer is at least `margin` away.
    pub fn truncate(&self, boundary: u64, margin: u64) -> bool {
        if self.read_pos() + margin >= boundary { return false; }
        self.written.store(boundary, Release);
        true
    }
}
