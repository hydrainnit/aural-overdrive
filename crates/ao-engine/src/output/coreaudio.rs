//! CoreAudio HAL output. Talks to the device directly (no AudioUnit graph): sets the nominal rate and
//! physical format, optionally takes hog mode, and restores everything on drop.
use super::*;
use std::{ffi::c_void, ptr, sync::atomic::{AtomicBool, Ordering::*}, sync::Arc, time::{Duration, Instant}};

type Id = u32;
type Status = i32;
#[repr(C)]
#[derive(Clone, Copy)]
struct Addr { sel: u32, scope: u32, el: u32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Asbd { rate: f64, format: u32, flags: u32, bytes_per_packet: u32, frames_per_packet: u32, bytes_per_frame: u32, channels: u32, bits: u32, reserved: u32 }
#[repr(C)]
#[derive(Clone, Copy)]
struct Ranged { fmt: Asbd, min: f64, max: f64 }
#[repr(C)]
struct AudioBuffer { channels: u32, bytes: u32, data: *mut c_void }
#[repr(C)]
struct BufferList { n: u32, buffers: [AudioBuffer; 1] }
type IoProc = extern "C" fn(Id, *const c_void, *const c_void, *const c_void, *mut BufferList, *const c_void, *mut c_void) -> Status;
type IoProcId = *mut c_void;
type Listener = extern "C" fn(Id, u32, *const Addr, *mut c_void) -> Status;

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(o: Id, a: *const Addr, qs: u32, q: *const c_void, size: *mut u32) -> Status;
    fn AudioObjectGetPropertyData(o: Id, a: *const Addr, qs: u32, q: *const c_void, size: *mut u32, d: *mut c_void) -> Status;
    fn AudioObjectSetPropertyData(o: Id, a: *const Addr, qs: u32, q: *const c_void, size: u32, d: *const c_void) -> Status;
    fn AudioObjectAddPropertyListener(o: Id, a: *const Addr, l: Listener, c: *mut c_void) -> Status;
    fn AudioObjectRemovePropertyListener(o: Id, a: *const Addr, l: Listener, c: *mut c_void) -> Status;
    fn AudioDeviceCreateIOProcID(d: Id, p: IoProc, c: *mut c_void, out: *mut IoProcId) -> Status;
    fn AudioDeviceDestroyIOProcID(d: Id, p: IoProcId) -> Status;
    fn AudioDeviceStart(d: Id, p: IoProcId) -> Status;
    fn AudioDeviceStop(d: Id, p: IoProcId) -> Status;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringGetCString(s: *const c_void, buf: *mut i8, len: isize, enc: u32) -> u8;
    fn CFRelease(s: *const c_void);
}

const fn cc(s: &[u8; 4]) -> u32 { u32::from_be_bytes(*s) }
const SYSTEM: Id = 1;
const GLOB: u32 = cc(b"glob");
const OUT: u32 = cc(b"outp");
const LPCM: u32 = cc(b"lpcm");
fn addr(sel: &[u8; 4], scope: u32) -> Addr { Addr { sel: cc(sel), scope, el: 0 } }

fn get<T: Copy + Default>(o: Id, sel: &[u8; 4], scope: u32) -> Option<T> {
    let (mut v, mut n) = (T::default(), std::mem::size_of::<T>() as u32);
    (unsafe { AudioObjectGetPropertyData(o, &addr(sel, scope), 0, ptr::null(), &mut n, &mut v as *mut T as *mut c_void) } == 0).then_some(v)
}
fn set<T>(o: Id, sel: &[u8; 4], scope: u32, v: &T) -> bool {
    unsafe { AudioObjectSetPropertyData(o, &addr(sel, scope), 0, ptr::null(), std::mem::size_of::<T>() as u32, v as *const T as *const c_void) == 0 }
}
fn list<T: Copy>(o: Id, sel: &[u8; 4], scope: u32) -> Vec<T> {
    let (a, mut n) = (addr(sel, scope), 0u32);
    if unsafe { AudioObjectGetPropertyDataSize(o, &a, 0, ptr::null(), &mut n) } != 0 || n == 0 { return vec![]; }
    let cap = n as usize / std::mem::size_of::<T>();
    let mut v: Vec<T> = Vec::with_capacity(cap);
    if unsafe { AudioObjectGetPropertyData(o, &a, 0, ptr::null(), &mut n, v.as_mut_ptr() as *mut c_void) } != 0 { return vec![]; }
    unsafe { v.set_len((n as usize / std::mem::size_of::<T>()).min(cap)) };
    v
}
fn string(o: Id, sel: &[u8; 4]) -> Option<String> {
    let p = get::<usize>(o, sel, GLOB)? as *const c_void;
    if p.is_null() { return None; }
    let mut b = [0i8; 512];
    let ok = unsafe { let r = CFStringGetCString(p, b.as_mut_ptr(), 512, 0x0800_0100); CFRelease(p); r };
    (ok != 0).then(|| unsafe { std::ffi::CStr::from_ptr(b.as_ptr()) }.to_string_lossy().into_owned())
}
fn streams(d: Id) -> Vec<Id> { list(d, b"stm#", OUT) }
fn wait(limit_ms: u64, mut f: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    loop { if f() { return true; } if t.elapsed() > Duration::from_millis(limit_ms) { return false; } std::thread::sleep(Duration::from_millis(8)); }
}
fn channels(d: Id) -> u32 { streams(d).into_iter().filter_map(|s| get::<Asbd>(s, b"sfmt", GLOB)).map(|f| f.channels).sum::<u32>().max(1) }
fn set_rate(d: Id, rate: f64) -> bool {
    if get::<f64>(d, b"nsrt", GLOB) == Some(rate) { return true; }
    set(d, b"nsrt", GLOB, &rate) && wait(1500, || get::<f64>(d, b"nsrt", GLOB) == Some(rate))
}
fn rates(d: Id) -> Vec<u32> {
    let r: Vec<[f64; 2]> = list(d, b"nsr#", GLOB);
    let mut v: Vec<u32> = [44100u32, 48000, 88200, 96000, 176400, 192000, 352800, 384000, 705600, 768000].into_iter()
        .filter(|x| r.iter().any(|q| q[0] <= *x as f64 && *x as f64 <= q[1])).collect();
    v.dedup();
    v
}

pub struct CoreAudio;
impl CoreAudio {
    fn find(&self, id: &Option<String>) -> Option<Id> {
        match id {
            None => get::<Id>(SYSTEM, b"dOut", GLOB).filter(|d| *d != 0),
            Some(u) => list::<Id>(SYSTEM, b"dev#", GLOB).into_iter().find(|d| string(*d, b"uid ").as_ref() == Some(u)),
        }
    }
}
fn kind(d: Id) -> &'static str {
    match get::<u32>(d, b"tran", GLOB).map(|t| t.to_be_bytes()) {
        Some([b'b', b'l', b't', b'n']) => "Built-in", Some([b'u', b's', b'b', b' ']) => "USB", Some([b'b', b'l', b'u', b'e']) | Some([b'b', b'l', b'e', b'a']) => "Bluetooth",
        Some([b'h', b'd', b'm', b'i']) => "HDMI", Some([b'd', b'p', b'r', b't']) => "DisplayPort", Some([b'a', b'i', b'r', b'p']) => "AirPlay",
        Some([b't', b'h', b'u', b'n']) => "Thunderbolt", Some([b'v', b'i', b'r', b't']) => "Virtual", _ => "Audio device",
    }
}

impl Backend for CoreAudio {
    fn devices(&self) -> Vec<DeviceInfo> {
        let def = self.find(&None);
        list::<Id>(SYSTEM, b"dev#", GLOB).into_iter().filter(|d| !streams(*d).is_empty())
            .filter_map(|d| Some(DeviceInfo { id: string(d, b"uid ")?, name: string(d, b"lnam")?, is_default: Some(d) == def, rates: rates(d), kind: kind(d).into(), channels: channels(d) })).collect()
    }
    fn default_id(&self) -> Option<String> { self.find(&None).and_then(|d| string(d, b"uid ")) }

    fn open(&self, req: &Request, mut r: Renderer) -> Result<Box<dyn Stream>, String> {
        let dev = self.find(&req.device).ok_or("Output device not found")?;
        let stream = *streams(dev).first().ok_or("Device has no output")?;
        let mut saved = Saved { dev, stream, rate: get(dev, b"nsrt", GLOB), phys: get(stream, b"pft ", GLOB), hogged: false };
        let mut mode = req.mode;
        let mut note = None;
        if mode == OutputMode::Exclusive {
            let pid = std::process::id() as i32;
            set(dev, b"oink", GLOB, &pid);
            if wait(400, || get::<i32>(dev, b"oink", GLOB) == Some(pid)) { saved.hogged = true; }
            else { mode = OutputMode::MatchRate; note = Some("Exclusive access refused: another app holds the device".to_string()); }
        }
        if mode != OutputMode::Shared {
            let ok = fallback_rates(req.rate).into_iter().filter(|x| rates(dev).contains(x)).any(|x| set_rate(dev, x as f64));
            if !ok { return Err("The device refused every sample rate".into()); }
        }
        let rate: f64 = get(dev, b"nsrt", GLOB).ok_or("Cannot read the device rate")?;
        if mode == OutputMode::Exclusive {
            // Deepest linear integer format at this rate.
            let cur: Asbd = get(stream, b"pft ", GLOB).unwrap_or_default();
            let best = list::<Ranged>(stream, b"pfta", GLOB).into_iter()
                .filter(|f| f.fmt.format == LPCM && f.fmt.channels == cur.channels && f.min <= rate && rate <= f.max && f.fmt.flags & 1 == 0)
                .max_by_key(|f| f.fmt.bits);
            if let Some(mut b) = best {
                b.fmt.rate = rate;
                if b.fmt.bits > cur.bits && set(stream, b"pft ", GLOB, &b.fmt) { wait(500, || get::<Asbd>(stream, b"pft ", GLOB).map(|x| x.bits) == Some(b.fmt.bits)); }
            }
        }
        let phys: Asbd = get(stream, b"pft ", GLOB).unwrap_or_default();
        let virt: Asbd = get(stream, b"sfmt", GLOB).ok_or("Cannot read the stream format")?;
        if virt.format != LPCM || virt.flags & 1 == 0 || virt.bits != 32 { return Err("Unexpected device stream format".into()); }
        // Float mixers carry 24 bits exactly, which is also the most a DAC can resolve.
        let bits = if phys.bits == 0 || phys.flags & 1 == 1 { 24 } else { phys.bits };
        r.configure(rate as u32, bits);
        let frames: u32 = if rate > 100_000.0 { 2048 } else { 1024 };
        set(dev, b"fsiz", GLOB, &frames);
        let buf: u32 = get(dev, b"fsiz", GLOB).unwrap_or(frames);
        let lat = buf + get::<u32>(dev, b"ltnc", OUT).unwrap_or(0) + get::<u32>(dev, b"saft", OUT).unwrap_or(0) + get::<u32>(stream, b"ltnc", GLOB).unwrap_or(0);
        if kind(dev) == "Built-in" && get::<u32>(dev, b"ssrc", OUT).map(|s| s.to_be_bytes()) == Some(*b"ispk") {
            note.get_or_insert("Apple's speaker processing runs after the driver on built-in speakers".into());
        } else if kind(dev) == "Bluetooth" { note.get_or_insert("Bluetooth re-encodes audio on its way to the headphones".into()); }

        let wide = r.channels() as u32;
        let ctx = Box::new(Ctx { r, tmp: vec![0.0; 98304] });
        let alive = Arc::new(AtomicBool::new(true));
        let mut s = CaStream { dev, proc: ptr::null_mut(), ctx: Box::into_raw(ctx), saved, hog: mode == OutputMode::Exclusive, rate,
            info: OutputInfo { device_id: string(dev, b"uid ").unwrap_or_default(), device: string(dev, b"lnam").unwrap_or_default(), rate: rate as u32, bits, mode, channels: wide, latency_frames: lat, note }, alive };
        unsafe {
            AudioObjectAddPropertyListener(dev, &addr(b"livn", GLOB), gone, Arc::as_ptr(&s.alive) as *mut c_void);
            if AudioDeviceCreateIOProcID(dev, io, s.ctx as *mut c_void, &mut s.proc) != 0 { return Err("Could not attach to the device".into()); }
            if AudioDeviceStart(dev, s.proc) != 0 { return Err("The device would not start".into()); }
        }
        Ok(Box::new(s))
    }
}

struct Ctx { r: Renderer, tmp: Vec<f32> }
extern "C" fn gone(_: Id, _: u32, _: *const Addr, c: *mut c_void) -> Status { unsafe { &*(c as *const AtomicBool) }.store(false, Release); 0 }
extern "C" fn io(_: Id, _: *const c_void, _: *const c_void, _: *const c_void, out: *mut BufferList, _: *const c_void, c: *mut c_void) -> Status {
    let ctx = unsafe { &mut *(c as *mut Ctx) };
    let bufs = unsafe { std::slice::from_raw_parts_mut((*out).buffers.as_mut_ptr(), (*out).n as usize) };
    let Some(first) = bufs.first() else { return 0 };
    let ch = first.channels.max(1) as usize;
    let frames = first.bytes as usize / 4 / ch;
    if ch == 2 && ctx.r.channels() == 2 && !first.data.is_null() {
        ctx.r.render(unsafe { std::slice::from_raw_parts_mut(first.data as *mut f32, frames * 2) });
        for b in &bufs[1..] { if !b.data.is_null() { unsafe { ptr::write_bytes(b.data as *mut u8, 0, b.bytes as usize) } } }
        return 0;
    }
    let w = ctx.r.channels();
    let n = (frames * w).min(ctx.tmp.len() / w * w);
    ctx.r.render(&mut ctx.tmp[..n]);
    let mut base = 0;
    for b in bufs {
        if b.data.is_null() { continue; }
        let c = b.channels.max(1) as usize;
        let d = unsafe { std::slice::from_raw_parts_mut(b.data as *mut f32, b.bytes as usize / 4) };
        for (i, f) in d.chunks_exact_mut(c).enumerate() {
            for (k, s) in f.iter_mut().enumerate() { *s = if base + k < w && (i + 1) * w <= n { ctx.tmp[i * w + base + k] } else { 0.0 }; }
        }
        base += c;
    }
    0
}

/// Device settings to put back when we let go.
struct Saved { dev: Id, stream: Id, rate: Option<f64>, phys: Option<Asbd>, hogged: bool }
impl Drop for Saved {
    fn drop(&mut self) {
        if let Some(p) = self.phys { if self.hogged && get::<Asbd>(self.stream, b"pft ", GLOB) != Some(p) { set(self.stream, b"pft ", GLOB, &p); } }
        if let Some(r) = self.rate { set_rate(self.dev, r); }
        if self.hogged { set(self.dev, b"oink", GLOB, &-1i32); }
    }
}
struct CaStream { dev: Id, proc: IoProcId, ctx: *mut Ctx, #[allow(dead_code)] saved: Saved, hog: bool, rate: f64, info: OutputInfo, alive: Arc<AtomicBool> }
unsafe impl Send for CaStream {}
impl Stream for CaStream {
    fn info(&self) -> &OutputInfo { &self.info }
    fn alive(&self) -> bool {
        self.alive.load(Acquire) && get::<f64>(self.dev, b"nsrt", GLOB) == Some(self.rate)
            && (!self.hog || get::<i32>(self.dev, b"oink", GLOB) == Some(std::process::id() as i32))
    }
}
impl Drop for CaStream {
    fn drop(&mut self) {
        unsafe {
            if !self.proc.is_null() { AudioDeviceStop(self.dev, self.proc); AudioDeviceDestroyIOProcID(self.dev, self.proc); }
            AudioObjectRemovePropertyListener(self.dev, &addr(b"livn", GLOB), gone, Arc::as_ptr(&self.alive) as *mut c_void);
            drop(Box::from_raw(self.ctx));
        }
    }
}
