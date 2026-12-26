//! WASAPI output for Windows.
//!
//! Exclusive mode bypasses the Windows mixer: samples go to the driver as integers at the file's own rate.
//! It is polled with a deep buffer rather than event-driven, because event-driven exclusive streams are
//! known to stutter on the standard Windows USB audio driver, which most USB DACs use.
use super::*;
use ::wasapi::*;
use std::{sync::{atomic::{AtomicBool, Ordering::*}, mpsc, Arc}, thread::JoinHandle, time::Duration};
use windows::{core::w, Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW}};

pub struct Wasapi;
fn e(x: WasapiError) -> String { x.to_string() }
fn device(id: &Option<String>) -> Result<Device, String> {
    let _ = initialize_mta().ok();
    let en = DeviceEnumerator::new().map_err(e)?;
    match id { Some(i) => en.get_device(i), None => en.get_default_device(&Direction::Render) }.map_err(|_| "Output device not found".into())
}

impl Backend for Wasapi {
    fn devices(&self) -> Vec<DeviceInfo> {
        let def = self.default_id();
        let _ = initialize_mta().ok();
        let Ok(en) = DeviceEnumerator::new() else { return vec![] };
        let Ok(col) = en.get_device_collection(&Direction::Render) else { return vec![] };
        (0..col.get_nbr_devices().unwrap_or(0)).filter_map(|i| {
            let d = col.get_device_at_index(i).ok()?;
            let id = d.get_id().ok()?;
            Some(DeviceInfo { is_default: Some(&id) == def.as_ref(), id, name: d.get_friendlyname().ok()?, rates: vec![], kind: d.get_interface_friendlyname().unwrap_or_default(), channels: d.get_iaudioclient().ok().and_then(|c| c.get_mixformat().ok()).map(|f| f.get_nchannels() as u32).unwrap_or(2) })
        }).collect()
    }
    fn default_id(&self) -> Option<String> { device(&None).ok()?.get_id().ok() }

    fn open(&self, req: &Request, r: Renderer) -> Result<Box<dyn Stream>, String> {
        let (tx, rx) = mpsc::channel();
        let run = Arc::new(AtomicBool::new(true));
        let alive = Arc::new(AtomicBool::new(true));
        let (dev, rate, mode, run2, alive2) = (req.device.clone(), req.rate, req.mode, run.clone(), alive.clone());
        // COM objects stay on the thread that made them.
        let join = std::thread::Builder::new().name("ao-wasapi".into()).spawn(move || {
            let mut task = 0u32;
            let mm = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task) };
            if let Err(m) = session(dev, rate, mode, r, &run2, &tx) { let _ = tx.send(Err(m)); }
            alive2.store(false, Release);
            if let Ok(h) = mm { unsafe { let _ = AvRevertMmThreadCharacteristics(h); } }
        }).map_err(|x| x.to_string())?;
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(info)) => Ok(Box::new(WsStream { info, run, alive, join: Some(join) })),
            Ok(Err(m)) => { let _ = join.join(); Err(m) }
            Err(_) => { run.store(false, Release); Err("The output device did not respond".into()) }
        }
    }
}

/// How samples are packed for the driver.
#[derive(Clone, Copy, PartialEq)]
enum Pack { I32, I24, I16, F32 }

fn pack(src: &[f32], w: usize, fmt: Pack, ch: usize, out: &mut Vec<u8>) {
    out.clear();
    for f in src.chunks_exact(w) {
        for c in 0..ch {
            // Mono devices get the average; extra channels stay silent.
            let x = if ch == 1 { (f[0] + f[1]) * 0.5 } else if c < w { f[c] } else { 0.0 } as f64;
            match fmt {
                // 24-bit samples scale to integers exactly; `as` saturates at full scale.
                Pack::I32 => out.extend_from_slice(&((x * 2_147_483_648.0).round() as i32).to_le_bytes()),
                Pack::I24 => out.extend_from_slice(&((x * 8_388_608.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32).to_le_bytes()[..3]),
                Pack::I16 => out.extend_from_slice(&((x * 32_768.0).round() as i16).to_le_bytes()),
                Pack::F32 => out.extend_from_slice(&(x as f32).to_le_bytes()),
            }
        }
    }
}

fn exclusive(dev: &Device, want: u32, ch: usize) -> Result<(AudioClient, WaveFormat, Pack, u32, bool), String> {
    let kinds = [(32, 32, Pack::I32, 32), (32, 24, Pack::I32, 24), (24, 24, Pack::I24, 24), (16, 16, Pack::I16, 16)];
    let mut last = String::from("The device accepts no exclusive format");
    for rate in fallback_rates(want) {
        for (store, valid, p, bits) in kinds {
            let mut client = dev.get_iaudioclient().map_err(e)?;
            let Ok(fmt) = client.is_supported_exclusive_with_quirks(&WaveFormat::new(store, valid, &SampleType::Int, rate as usize, ch, None)) else { continue };
            let (def, _) = client.get_device_period().map_err(e)?;
            let period = client.calculate_aligned_period_near(def, Some(128), &fmt).map_err(e)?;
            for polled in [true, false] {
                let mode = |period| if polled { StreamMode::PollingExclusive { buffer_duration_hns: period * 6, period_hns: period } } else { StreamMode::EventsExclusive { period_hns: period } };
                match client.initialize_client(&fmt, &Direction::Render, &mode(period)) {
                    Ok(()) => return Ok((client, fmt, p, bits, polled)),
                    Err(x) => last = e(x),
                }
                // On a misaligned buffer the driver reports the size it wants; retry once on a fresh client.
                let aligned = client.get_buffer_size().ok().map(|n| calculate_period_100ns(n as i64, rate as i64));
                client = dev.get_iaudioclient().map_err(e)?;
                if let (Some(a), false) = (aligned, polled) {
                    if client.initialize_client(&fmt, &Direction::Render, &mode(a)).is_ok() { return Ok((client, fmt, p, bits, polled)); }
                    client = dev.get_iaudioclient().map_err(e)?;
                }
            }
        }
    }
    Err(last)
}

fn session(id: Option<String>, want: u32, mode: OutputMode, mut r: Renderer, run: &AtomicBool, tx: &mpsc::Sender<Result<OutputInfo, String>>) -> Result<(), String> {
    let dev = device(&id)?;
    let mut note = None;
    let mut got = None;
    if mode == OutputMode::Exclusive {
        match exclusive(&dev, want, r.channels()) {
            Ok(x) => got = Some((x, OutputMode::Exclusive)),
            Err(m) => note = Some(format!("Exclusive mode unavailable: {m}")),
        }
    }
    let ((client, fmt, p, bits, polled), mode) = match got {
        Some(g) => g,
        None => {
            let mut client = dev.get_iaudioclient().map_err(e)?;
            let mix = client.get_mixformat().map_err(e)?;
            let fmt = WaveFormat::new(32, 32, &SampleType::Float, mix.get_samplespersec() as usize, mix.get_nchannels() as usize, None);
            client.initialize_client(&fmt, &Direction::Render, &StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 400_000 }).map_err(e)?;
            ((client, fmt, Pack::F32, 24, false), OutputMode::Shared)
        }
    };
    let (rate, ch) = (fmt.get_samplespersec(), fmt.get_nchannels() as usize);
    let total = client.get_buffer_size().map_err(e)?;
    let event = if polled { None } else { Some(client.set_get_eventhandle().map_err(e)?) };
    let render = client.get_audiorenderclient().map_err(e)?;
    r.configure(rate, bits);
    let w = r.channels();
    let info = OutputInfo { device_id: dev.get_id().unwrap_or_default(), device: dev.get_friendlyname().unwrap_or_else(|_| "Output".into()), rate, bits, mode, channels: w as u32, latency_frames: total, note };

    let mut f = vec![0f32; total as usize * w];
    let mut bytes = Vec::with_capacity(total as usize * ch * 4);
    let mut push = |n: usize| -> Result<(), String> {
        r.render(&mut f[..n * w]);
        pack(&f[..n * w], w, p, ch, &mut bytes);
        render.write_to_device(n, &bytes, None).map_err(e)
    };
    push(total as usize)?;
    client.start_stream().map_err(e)?;
    let _ = tx.send(Ok(info));
    let nap = Duration::from_secs_f64(total as f64 / rate as f64 / 6.0);
    while run.load(Acquire) {
        match &event { Some(h) => { if h.wait_for_event(1000).is_err() { break; } } None => std::thread::sleep(nap) }
        let n = client.get_available_space_in_frames().map_err(e)? as usize;
        if n > 0 { push(n)?; }
    }
    let _ = client.stop_stream();
    Ok(())
}

struct WsStream { info: OutputInfo, run: Arc<AtomicBool>, alive: Arc<AtomicBool>, join: Option<JoinHandle<()>> }
impl Stream for WsStream {
    fn info(&self) -> &OutputInfo { &self.info }
    fn alive(&self) -> bool { self.alive.load(Acquire) }
}
impl Drop for WsStream {
    fn drop(&mut self) { self.run.store(false, Release); if let Some(j) = self.join.take() { let _ = j.join(); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packing_24_bit_is_exact() {
        for v in [-8_388_608i32, -8_388_607, -1, 0, 1, 12345, 8_388_607] {
            let x = v as f32 / 8_388_608.0;
            let mut b = Vec::new();
            pack(&[x, x], 2, Pack::I32, 2, &mut b);
            assert_eq!(i32::from_le_bytes(b[..4].try_into().unwrap()), v << 8);
            pack(&[x, x], 2, Pack::I24, 2, &mut b);
            assert_eq!(&b[..3], &v.to_le_bytes()[..3]);
        }
    }
}
