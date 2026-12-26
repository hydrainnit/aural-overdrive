//! Sound: the signal path, then the equalizer, output, room and timing, a tab each.
use super::{browse::{begin, TOP}, settings::{chips, dial, panel, switch}, shell::WinCmd, *};
use crate::more::Pick;
use ao_dsp::{eq, spatial};
use ao_engine::{signal::khz, Verdict};

/// Measured heads that can be fetched on request: name, file on sofacoustics.org, note.
pub const HEADS: [(&str, &str, &str); 4] = [("MIT KEMAR", "mit/mit_kemar_normal_pinna.sofa", "The classic studio mannequin"), ("CIPIC 003", "cipic/subject_003.sofa", "A listener from UC Davis"), ("Cologne KU100", "thk/HRIR_L2702.sofa", "Neumann’s dummy head, measured very finely"), ("SADIE D1", "sadie/D1_48K_24bit_256tap_FIR_SOFA.sofa", "KU100 from the University of York")];
const TABS: [&str; 4] = ["Equalizer", "Output", "Room", "Timing"];
pub fn wrap(ui: &mut Ui, x: f32, y: f32, w: f32, s: &str, st: Style, c: [f32; 4]) -> f32 { let r = ui.t.shape(s, st, Some(w)); ui.run(&r, x, y, c, 1.0); r.h }

pub fn page(ui: &mut Ui, st: &mut State, r: Rect, dy: f32, cmd: &mut Vec<WinCmd>) {
    let hk = id("snd-h", st.more.sound_tab as u64);
    let content = ui.scroll_end(hk).max(700.0);
    let o = begin(ui, st, r, content);
    let mut y = TOP + dy - o;

    ui.text(r.x - 3.0, y, "SOUND", DISPLAY, ui.head);
    y += 112.0;
    path(ui, st, rect(r.x, y, r.w, 168.0));
    y += 186.0;
    if let (Some(i), _) = ui.segments(id("snd-tab", 0), r.x, y, &TABS, st.more.sound_tab.min(3)) { st.more.sound_tab = i; }
    y += 52.0;
    y += match st.more.sound_tab { 0 => equalizer(ui, st, r, y, cmd), 1 => output(ui, st, r, y), 2 => room(ui, st, r, y, cmd), _ => timing(ui, st, r, y) };
    ui.scroll(hk, rect(0.0, 0.0, 0.0, 0.0), y + o - dy + ui.foot + 10.0);
    ui.pop_clip();
}

fn output(ui: &mut Ui, st: &mut State, r: Rect, y0: f32) -> f32 {
    let s = ui.skin;
    let devs = st.status.devices.clone();
    let half = (r.w - 20.0) / 2.0;
    let lh = (110.0 + devs.len() as f32 * 46.0).max(396.0);
    let c = rect(r.x, y0, half, lh);
    panel(ui, c);
    ui.text(c.x + 22.0, c.y + 18.0, "Output device", TITLE, s.ink);
    let all = std::iter::once((None, "System default".to_string(), devs.iter().find(|d| d.is_default).map(|d| d.name.clone()).unwrap_or_default())).chain(devs.iter().map(|d| (Some(d.id.clone()), d.name.clone(), [d.kind.clone(), if d.channels > 2 { format!("{} channels", d.channels) } else { String::new() }, d.rates.iter().max().map(|m| format!("up to {}", khz(*m))).unwrap_or_default()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "))));
    for (i, (did, name, sub)) in all.enumerate() {
        let b = rect(c.x + 10.0, c.y + 56.0 + i as f32 * 46.0, c.w - 20.0, 44.0);
        let q = ui.button(id("dev", i as u64), b);
        let on = st.set.device == did;
        let h = ui.on(id("devh", i as u64), q.hover);
        ui.fill(b, 11.0, a(s.ink, 0.06 * h + if on { 0.07 } else { 0.0 }));
        ui.text_in(b.x + 12.0, b.y + 4.5, b.w - 60.0, &name, style(Face::Medium, 13.5), s.ink);
        ui.text_in(b.x + 12.0, b.y + 23.5, b.w - 60.0, &sub, style(Face::Text, 11.5), s.ink3);
        if on { ui.icon(Icon::Check, b.r() - 20.0, b.cy(), 17.0, s.accent); }
        if q.clicked && !on { st.set.device = did; st.output_changed(); let l = st.lag(); st.engine.set_lag(l); }
    }
    let c = rect(r.x + half + 20.0, y0, half, lh);
    panel(ui, c);
    let (x, w) = (c.x + 22.0, c.w - 44.0);
    ui.text(x, c.y + 18.0, "Delivery", TITLE, s.ink);
    let mac = cfg!(target_os = "macos");
    let names: &[&str] = if mac { &["Shared", "Match rate", "Exclusive"] } else { &["Shared", "Exclusive"] };
    let sel = if mac { st.set.mode as usize } else { (st.set.mode == 2) as usize };
    if let (Some(i), _) = ui.segments(id("mode-seg", 0), x, c.y + 56.0, names, sel) { st.set.mode = if mac { i as u8 } else { i as u8 * 2 }; st.output_changed(); }
    let why = match (sel, mac) { (0, _) => "Plays alongside other apps. Music is resampled to the system’s rate when they differ.", (1, true) => "Switches the device to each track’s own rate, so nothing is resampled. Other apps can still be heard.", _ => "AO takes the device for itself and sends each track at its own rate and depth. Other apps go quiet." };
    wrap(ui, x, c.y + 98.0, w, why, BODY, s.ink2);
    ui.text(x, c.y + 150.0, "Even out loudness", HEAD, s.ink);
    if let (Some(i), _) = ui.segments(id("norm-seg", 0), x, c.y + 174.0, &["Off", "By track", "By album"], st.set.normalization as usize) { st.set.normalization = i as u8; st.output_changed(); }
    if st.set.normalization > 0 {
        if let Some(v) = dial(ui, "goff", rect(x, c.y + 224.0, w, 40.0), "Overall level", &format!("{:+.1} dB", st.set.gain_offset), (st.set.gain_offset + 12.0) / 24.0) { let g = ((v * 24.0 - 12.0) * 2.0).round() / 2.0; if g != st.set.gain_offset { st.set.gain_offset = g; st.output_changed(); } }
    } else { ui.text_in(x, c.y + 226.0, w, "Every track plays at the level it was mastered at", BODY, s.ink3); }
    if let Some(v) = dial(ui, "xf", rect(x, c.y + 286.0, w, 40.0), "Headphone crossfeed", &if st.set.crossfeed <= 0.0 { "Off".into() } else { format!("{:.0} %", st.set.crossfeed * 100.0) }, st.set.crossfeed) { st.set.crossfeed = if v < 0.02 { 0.0 } else { v }; st.dsp_changed(); }
    ui.text_in(x, c.y + 334.0, w, "Lets each ear hear a little of the other side, as speakers do", BODY, s.ink3);
    let y = y0 + lh + 20.0;
    let c = rect(r.x, y, r.w, 90.0);
    panel(ui, c);
    if switch(ui, "dop", rect(c.x + 22.0, c.y + 18.0, c.w - 44.0, 50.0), "Send DSD untouched (DoP)", "For DACs that decode DSD, in Exclusive mode. Any other device plays it as noise, so leave this off unless yours supports it.", st.set.dop).0 { st.set.dop = !st.set.dop; st.output_changed(); }
    y + 110.0 - y0
}

const LAYOUTS: [(u8, &str); 9] = [(0, "As recorded"), (2, "Stereo"), (4, "Quad"), (6, "5.1"), (7, "6.1"), (8, "7.1"), (52, "5.1.2"), (10, "7.1.2"), (12, "7.1.4")];

fn room(ui: &mut Ui, st: &mut State, r: Rect, y0: f32, cmd: &mut Vec<WinCmd>) -> f32 {
    let s = ui.skin;
    let half = (r.w - 20.0) / 2.0;
    let h = 574.0;
    let c = rect(r.x, y0, half, h);
    panel(ui, c);
    ui.text(c.x + 22.0, c.y + 18.0, "The room", TITLE, s.ink);
    ui.text_in(c.x + 22.0, c.y + 50.0, c.w - 44.0, "Click a speaker to hear where it stands", BODY, s.ink3);
    // How many speakers there are to hear: the source's own, the chosen stage, or the device's.
    let src = st.status.path.as_ref().map(|p| p.source.channels as usize).unwrap_or(2).max(2);
    let dev = st.status.devices.iter().find(|d| st.set.device.as_ref().map_or(d.is_default, |x| *x == d.id)).map(|d| d.channels as usize).unwrap_or(2).max(2);
    let n = if st.set.headphones { if st.set.speakers > 0 { st.set.speakers as usize } else if st.set.upmix > 0 && src == 2 { [2, 4, 6, 8][st.set.upmix.min(3) as usize] } else { src } } else { dev.min(12) };
    let sp = spatial::layout(n);
    let (cx, cy) = (c.cx(), c.y + 296.0);
    let rad = (c.w * 0.36).min(186.0);
    for (k, al) in [(1.0, 0.16), (0.66, 0.08), (0.33, 0.06)] { ui.outline(rect(cx - rad * k, cy - rad * k, rad * 2.0 * k, rad * 2.0 * k), rad * k, a(s.ink, al), 1.0); }
    // The listener, facing up the page.
    let hd = if st.set.headphones { s.accent } else { s.ink2 };
    ui.fill(rect(cx - 5.0, cy - 27.0, 10.0, 12.0), 5.0, a(hd, 0.7)); ui.fill(rect(cx - 19.0, cy - 20.0, 38.0, 40.0), 19.0, hd);
    if st.set.headphones { for sx in [-1.0, 1.0] { ui.fill(rect(cx + sx * 21.0 - 5.0, cy - 11.0, 10.0, 22.0), 5.0, s.ink); } }
    let live = st.playing();
    let testing = st.more.probe.as_ref().map(|p| p.what).unwrap_or(-1);
    let count = sp.len();
    for (i, (name, p)) in sp.iter().enumerate() {
        let sub = name.contains("LFE");
        let mut az = p.az.to_radians() as f32;
        if count >= 2 && st.set.headphones && matches!(*name, "FL" | "FR") { az = az.signum() * st.set.front.to_radians(); }
        let k = if sub { 0.60 } else if p.el > 10.0 { 0.66 } else { 1.0 };
        let (px, py) = if sub { (cx + rad * 0.17, cy - rad * 0.74) } else { (cx + az.sin() * rad * k, cy - az.cos() * rad * k) };
        let b = rect(px - 17.0, py - 17.0, 34.0, 34.0);
        let q = ui.button(id("spk", i as u64), b);
        let h = ui.on(id("spkh", i as u64), q.hover || testing == i as i32);
        let beat = if testing == i as i32 { 0.5 + 0.5 * (ui.time * 9.0).sin().abs() } else if live { st.listen.level * 0.5 } else { 0.0 };
        if beat > 0.0 { let d = 20.0 + 12.0 * beat; ui.outline(rect(px - d, py - d, d * 2.0, d * 2.0), d, a(s.accent, 0.5 * beat), 1.5); }
        ui.fill(b, if p.el > 10.0 || sub { 17.0 } else { 9.0 }, mix(mix(s.bg, s.ink, 0.16), s.accent, h));
        ui.text_c(px, py - 7.0, name, style(Face::Semi, 10.5), mix(s.ink, s.on_accent, h.min(1.0)));
        if q.clicked { if testing == i as i32 { st.probe_end(false); } else { st.probe(&format!("ao:speaker/{i}/{n}"), i as i32); } }
        if q.hover { home::bubble(ui, px, py - 50.0, match *name { "FL" => "Front left", "FR" => "Front right", "C" => "Centre", "LFE" => "Bass channel", "SL" => "Side left", "SR" => "Side right", "BL" => "Back left", "BR" => "Back right", "BC" => "Back centre", "TL" => "Above, left", "TR" => "Above, right", "TFL" => "Above, front left", "TFR" => "Above, front right", "TBL" => "Above, back left", _ => "Above, back right" }); }
    }
    let by = c.b() - 56.0;
    let (hit, w) = ui.pill(id("spk-all", 0), c.x + 22.0, by, Some(if testing >= 0 { Icon::Pause } else { Icon::Play }), if testing >= 0 { "Stop the test" } else { "Go round the room" }, false);
    if hit { if testing >= 0 { st.more.round = false; st.probe_end(false); } else { st.more.round = true; st.probe(&format!("ao:speaker/0/{n}"), 0); } }
    ui.text_in(c.x + 38.0 + w, by + 10.5, c.w - w - 60.0, &format!("{} {}", spatial::layout_name(n), if st.set.headphones { "around your headphones" } else { "to your device" }), BODY, s.ink3);
    // One speaker after another.
    if st.more.round && testing >= 0 && st.engine.now().secs > 1.1 { let i = testing as usize + 1; if i < count { st.probe(&format!("ao:speaker/{i}/{n}"), i as i32); } else { st.more.round = false; st.probe_end(false); } }
    if testing >= 0 { ui.moving = true; }

    let c = rect(r.x + half + 20.0, y0, half, h);
    panel(ui, c);
    let (x, w) = (c.x + 22.0, c.w - 44.0);
    let inner = |y: f32| rect(x, c.y + y, w, 40.0);
    if switch(ui, "hp", inner(20.0), "Speakers in your headphones", "Places every channel around you as real speakers would be. Off for ordinary stereo.", st.set.headphones).0 { st.set.headphones = !st.set.headphones; st.output_changed(); }
    let mut changed = false;
    if st.set.headphones {
        ui.text(x, c.y + 92.0, "Speaker layout", HEAD, s.ink);
        let names: Vec<&str> = LAYOUTS.iter().map(|l| l.1).collect();
        let (hit, hh) = chips(ui, "slay", inner(116.0), &names, LAYOUTS.iter().position(|l| l.0 == st.set.speakers).unwrap_or(0));
        if let Some(i) = hit { st.set.speakers = LAYOUTS[i].0; changed = true; }
        let mut y = 124.0 + hh;
        for (k, label, v, lo, hi, show) in [("sz", "Room", &mut st.set.room_size, 0.0f32, 1.0f32, 0u8), ("ds", "Distance", &mut st.set.distance, 0.8, 5.0, 1), ("fr", "Front angle", &mut st.set.front, 15.0, 60.0, 2)] {
            let t = match show { 0 => if *v < 0.01 { "Dry".into() } else { format!("{:.0} %", *v * 100.0) }, 1 => format!("{:.1} m", *v), _ => format!("{:.0}°", *v) };
            if let Some(n) = dial(ui, k, inner(y), label, &t, (*v - lo) / (hi - lo)) { let step = [0.02, 0.1, 1.0][show as usize]; let n = ((lo + n * (hi - lo)) / step).round() * step; if (n - *v).abs() > step * 0.5 { *v = n; changed = true; } }
            y += 50.0;
        }
        y += 4.0;
        ui.text(x, c.y + y, "Whose ears", HEAD, s.ink);
        let have = st.set.sofa.as_ref().and_then(|p| p.file_stem()).map(|p| p.to_string_lossy().to_string());
        let mut heads = vec!["Small head", "Medium", "Large"]; if have.is_some() { heads.push("Measured"); }
        if let (Some(i), _) = ui.segments(id("head", 0), x, c.y + y + 24.0, &heads, (st.set.head as usize).min(heads.len() - 1)) { st.set.head = i as u8; changed = true; }
        y += 68.0;
        let mut cx2 = x;
        let (hit, cw) = ui.chip(id("hd-f", 0), cx2, c.y + y, "Open a SOFA file", false); if hit { cmd.push(WinCmd::Head); } cx2 += cw + 6.0;
        for (i, (n, f, _)) in HEADS.iter().enumerate() {
            let file = f.rsplit('/').next().unwrap(); let on = st.set.head == 3 && st.set.sofa.as_ref().and_then(|p| p.file_name()).is_some_and(|x| x == file);
            let got = ao_library::store::root_dir().join("heads").join(file).exists();
            let l = if st.more.head_busy == Some(i) { "Fetching…".into() } else if got { n.to_string() } else { format!("Get {n}") };
            let cw = ui.t.width(&l, style(Face::Medium, 12.0)) + 24.0;
            if cx2 + cw > c.r() - 16.0 { cx2 = x; y += 34.0; }
            if ui.chip(id("hd", i as u64), cx2, c.y + y, &l, on).0 && st.more.head_busy.is_none() { st.get_head(i); }
            cx2 += cw + 6.0;
        }
        ui.text_in(x, c.y + y + 36.0, w, "Fetched from sofacoustics.org when you ask, one file each", style(Face::Text, 11.5), s.ink3);
    } else {
        let up = ["Off", "Quad", "5.1", "7.1"];
        ui.text(x, c.y + 96.0, "Spread stereo over more speakers", HEAD, s.ink);
        if let (Some(i), _) = ui.segments(id("upm", 0), x, c.y + 120.0, &up, st.set.upmix.min(3) as usize) { st.set.upmix = i as u8; changed = true; }
        ui.text_in(x, c.y + 162.0, w, "For devices with more than two channels. The front pair keeps the original.", BODY, s.ink3);
        if switch(ui, "dirc", inner(200.0), "Send surround channels directly", "When the device has enough outputs, 5.1 and up go straight through. Otherwise they are folded to stereo.", st.set.direct).0 { st.set.direct = !st.set.direct; changed = true; }
    }
    if !st.set.headphones || st.set.speakers == 0 || st.set.speakers >= 6 {
        let y = if st.set.headphones { 520.0 } else { 280.0 };
        if !st.set.headphones {
            if let Some(v) = dial(ui, "lfe", inner(y), "Bass channel level in a fold-down", &if st.set.no_sub { "Left out".into() } else { format!("{:+.0} dB", st.set.lfe) }, (st.set.lfe + 12.0) / 24.0) { let n = (v * 24.0 - 12.0).round(); if n != st.set.lfe { st.set.lfe = n; changed = true; } }
            if switch(ui, "nosub", inner(y + 60.0), "Leave the bass channel out", "For small speakers that cannot carry it", st.set.no_sub).0 { st.set.no_sub = !st.set.no_sub; changed = true; }
        }
    } 
    if changed { st.output_changed(); }
    y0 + h + 20.0 - y0
}

fn timing(ui: &mut Ui, st: &mut State, r: Rect, y0: f32) -> f32 {
    let s = ui.skin;
    let half = (r.w - 20.0) / 2.0;
    let c = rect(r.x, y0, half, 330.0);
    panel(ui, c);
    let (x, w) = (c.x + 22.0, c.w - 44.0);
    ui.text(x, c.y + 18.0, "Picture and sound", TITLE, s.ink);
    wrap(ui, x, c.y + 52.0, w, "Wireless headphones play a little late. AO holds the visualizers and lyrics back by the same amount, so what you see is what you hear.", BODY, s.ink2);
    if switch(ui, "lagauto", rect(x, c.y + 116.0, w, 40.0), "Estimate from the device", &format!("Now holding back {} ms", st.lag()), st.set.lag_auto).0 { st.set.lag_auto = !st.set.lag_auto; let l = st.lag(); st.engine.set_lag(l); st.save_soon(); }
    if let Some(v) = dial(ui, "lag", rect(x, c.y + 184.0, w, 40.0), if st.set.lag_auto { "Fine adjustment" } else { "Delay" }, &if st.set.lag == 0 { "0 ms".into() } else { format!("{:+} ms", st.set.lag) }, (st.set.lag + 300) as f32 / 900.0) { let v = ((v * 900.0 - 300.0) / 5.0).round() as i32 * 5; if v != st.set.lag { st.set.lag = v; let l = st.lag(); st.engine.set_lag(l); st.save_soon(); } }
    if let Some(v) = dial(ui, "fade", rect(x, c.y + 246.0, w, 40.0), "Fade when pausing and resuming", &if st.set.fade_ms == 0 { "Off".into() } else { format!("{} ms", st.set.fade_ms) }, st.set.fade_ms as f32 / 1000.0) { let v = (v * 50.0).round() as u32 * 20; if v != st.set.fade_ms { st.set.fade_ms = v; st.output_changed(); } }
    let c = rect(r.x + half + 20.0, y0, half, 330.0);
    panel(ui, c);
    let x = c.x + 22.0;
    ui.text(x, c.y + 18.0, "Measure it by ear", TITLE, s.ink);
    let on = st.more.probe.as_ref().is_some_and(|p| p.what == -2);
    wrap(ui, x, c.y + 52.0, w, "AO plays a steady tick. Press the round button each time you hear it, eight times, and AO works out the delay.", BODY, s.ink2);
    let (cx, cy) = (c.cx(), c.y + 180.0);
    let b = rect(cx - 52.0, cy - 52.0, 104.0, 104.0);
    let q = ui.button(id("tap", 0), b);
    if on {
        ui.moving = true;
        let per = ao_engine::source::TICK_SECS;
        // Taps are set against when each tick left the engine, before any correction.
        let pos = st.engine.now().secs;
        for i in 0..8 { let an = i as f32 / 8.0 * std::f32::consts::TAU; let c = if i < st.more.taps.len() { s.accent } else { a(s.ink, 0.18) }; ui.fill(rect(cx + an.sin() * 72.0 - 4.0, cy - an.cos() * 72.0 - 4.0, 8.0, 8.0), 4.0, c); }
        if q.hover && ui.inp.pressed {
            let applied = st.lag() as f64 / 1000.0;
            // `now()` already includes the current correction; put it back to get the raw position.
            let raw = pos + applied;
            let d = (raw / per).fract() * per; let d = if d > per * 0.85 { d - per } else { d };
            st.more.taps.push(d);
            if st.more.taps.len() >= 8 {
                let mut v = std::mem::take(&mut st.more.taps); v.sort_by(f64::total_cmp);
                // The middle of the taps, less the usual human lead of a few milliseconds.
                let ms = ((v[3] + v[4]) * 500.0).round() as i32;
                let spread = ((v[6] - v[1]) * 1000.0) as i32;
                st.probe_end(false);
                if spread > 160 { st.toast("The taps were too uneven to measure. Try once more.", true); }
                else { st.set.lag_auto = false; st.set.lag = (ms / 5 * 5).clamp(-300, 600); let l = st.lag(); st.engine.set_lag(l); st.save_soon(); st.toast(format!("Delay set to {} ms", st.set.lag), false); }
            }
        }
    }
    let p = ui.anim(id("tap", 1), if q.held { 0.90 } else { 1.0 }, SURGE);
    ui.fill(b.scale(p), 52.0, if on { s.accent } else { a(s.ink, 0.10 + if q.hover { 0.06 } else { 0.0 }) });
    ui.text_c(cx, cy - 10.0, if on { "Tap" } else { "Start" }, style(Face::Title, 18.0), if on { s.on_accent } else { s.ink });
    if q.clicked && !on { st.more.taps.clear(); st.probe("ao:tick", -2); }
    if on { if ui.pill(id("tap-x", 0), x, c.b() - 54.0, None, "Stop", false).0 { st.more.taps.clear(); st.probe_end(false); } }
    350.0
}

/// Source, processing, output: what happens to the samples, in order.
fn path(ui: &mut Ui, st: &State, r: Rect) {
    let s = ui.skin;
    ui.card(r, 18.0, a(s.ink, 0.04), 0.0);
    let Some(p) = st.status.path.clone() else { ui.text(r.x + 22.0, r.y + 20.0, "Signal path", TITLE, s.ink); ui.text(r.x + 22.0, r.y + 56.0, "Play something to see exactly what happens to it on the way to your speakers.", BODY, s.ink2); return };
    let (col, word) = match p.verdict { Verdict::BitPerfect => (s.good, "Bit-perfect to the driver"), Verdict::Untouched => (s.eligible, "Untouched by AO"), Verdict::Processed => (s.warn, "Processed") };
    ui.text(r.x + 22.0, r.y + 18.0, "Signal path", TITLE, s.ink);
    let tw = ui.t.width(word, style(Face::Semi, 13.0));
    ui.text(r.r() - 22.0 - tw, r.y + 24.0, word, style(Face::Semi, 13.0), col);
    ui.fill(rect(r.r() - 38.0 - tw, r.y + 29.0, 8.0, 8.0), 4.0, col);
    let y = r.y + 74.0;
    let xs = [r.x + 30.0, r.x + r.w * 0.36, r.x + r.w * 0.72];
    ui.line((xs[0], y), (r.r() - 30.0, y), 2.0, a(s.ink, 0.12), a(s.ink, 0.12), 0.0, 0.0);
    if st.playing() && !st.set.reduce_motion {
        // Pulses travel at a steady pace and brighten with the level.
        let len = r.r() - 30.0 - xs[0];
        for i in 0..7 { let f = (st.drift.get() * 0.10 + i as f32 / 7.0).fract(); let x = xs[0] + len * f; let k = (f * 8.0).min((1.0 - f) * 8.0).min(1.0) * (0.35 + 0.65 * st.listen.level); let c = if f < 0.36 { s.ink } else { col }; ui.line((x - 26.0, y), (x, y), 2.0, a(c, 0.0), a(c, k), 0.0, 0.0); }
    }
    let src = &p.source;
    let depth = if src.lossy { src.codec.clone() } else if src.dsd_rate.is_some() { format!("{} {}", src.codec, khz(src.dsd_rate.unwrap())) } else { format!("{} {}-bit {}", src.codec, src.bits, khz(src.rate)) };
    let changes = if p.changes.is_empty() { "No changes to the samples".to_string() } else { p.changes.join(", ") };
    let cells = [("Source", depth, if src.channels == 2 { "Stereo".into() } else { format!("{} channels", src.channels) }), ("Processing", changes, String::new()), ("Output", p.output.device.clone(), format!("{}-bit {}, {}", p.output.bits, khz(p.output.rate), match p.output.mode { ao_engine::OutputMode::Exclusive => "exclusive", ao_engine::OutputMode::MatchRate => "matched rate", _ => "shared" }))];
    let hot = !p.changes.is_empty();
    for (i, (l, v, sub)) in cells.iter().enumerate() {
        let c = if i == 1 && hot { col } else { s.ink };
        ui.fill(rect(xs[i] - 6.0, y - 6.0, 12.0, 12.0), 6.0, s.bg); ui.outline(rect(xs[i] - 6.0, y - 6.0, 12.0, 12.0), 6.0, c, 2.0);
        let w = if i < 2 { xs[i + 1] - xs[i] - 24.0 } else { r.r() - xs[i] - 16.0 };
        section(ui, xs[i] - 6.0, y + 16.0, l);
        if i == 1 { wrap(ui, xs[i] - 6.0, y + 33.0, w, v, style(Face::Medium, 13.0), s.ink); } else { ui.text_in(xs[i] - 6.0, y + 33.0, w, v, style(Face::Medium, 13.0), s.ink); }
        ui.text_in(xs[i] - 6.0, y + 53.0, w, sub, MONO, s.ink3);
    }
    let note = p.notes.iter().find(|n| !n.starts_with("Shared with")).or(p.notes.first());
    if let Some(n) = note { ui.text_in(r.x + 24.0, r.b() - 24.0, r.w - 48.0, n, style(Face::Text, 11.5), s.ink3); }
}

fn equalizer(ui: &mut Ui, st: &mut State, r: Rect, y: f32, cmd: &mut Vec<WinCmd>) -> f32 {
    let s = ui.skin;
    let mut changed = false;
    let rowsn = st.set.bands.len();
    let c = rect(r.x, y, r.w, 480.0 + 48.0 + rowsn as f32 * 38.0 + 24.0);
    panel(ui, c);
    ui.text(c.x + 22.0, c.y + 18.0, "Equalizer", TITLE, s.ink);
    if ui.toggle(id("eq-on", 0), c.r() - 64.0, c.y + 20.0, st.set.eq_on) { st.set.eq_on = !st.set.eq_on; st.dsp_changed(); }
    // Hold to hear the music without the equalizer; let go and it returns.
    let (l, st2) = ("Hold to compare", style(Face::Medium, 12.0));
    let cw = ui.t.width(l, st2) + 24.0;
    let cb = rect(c.r() - 84.0 - cw, c.y + 18.0, cw, 28.0);
    let q = ui.button(id("eq-ab", 0), cb);
    ui.card(cb, 14.0, a(s.ink, if q.held { 0.16 } else { 0.05 }), 0.04); ui.text(cb.x + 12.0, cb.y + 6.0, l, st2, s.ink2);
    let hold = q.held && ui.inp.down;
    if hold && st.more.ab.is_none() { st.more.ab = Some(st.set.eq_on); let mut d = st.set.dsp(); d.eq_on = !d.eq_on; st.engine.set_dsp(d); }
    if !hold && st.more.ab.take().is_some() { st.dsp_changed(); }
    let shown_on = if hold { !st.set.eq_on } else { st.set.eq_on };
    let gx0 = c.x + 118.0;
    let g = rect(gx0, c.y + 92.0, c.r() - gx0 - 24.0, 286.0);
    let on = ui.anim(id("eq-lit", 0), if shown_on { 1.0 } else { 0.38 }, GLIDE);
    let (lo, hi, span) = (20f32, 20_000f32, 15f32);
    let fx = |f: f32| g.x + g.w * (f / lo).ln() / (hi / lo).ln();
    let xf = |x: f32| lo * (hi / lo).powf(((x - g.x) / g.w).clamp(0.0, 1.0));
    let gy = |d: f32| g.cy() - d / span * g.h * 0.5;
    // Preamp, standing beside the curve on the same scale.
    let px = c.x + 40.0;
    let pr = rect(px - 14.0, g.y, 28.0, g.h);
    let q = ui.button(id("eq-pre", 0), pr);
    let h = ui.on(id("eq-pre", 1), q.hover || q.held);
    ui.fill(rect(px - 2.0, g.y, 4.0, g.h), 2.0, a(s.ink, 0.14));
    let y0 = gy(0.0); let py = gy((st.set.preamp as f32).clamp(-15.0, 15.0));
    ui.fill(rect(px - 2.0, y0.min(py), 4.0, (y0 - py).abs()), 2.0, a(s.accent, on));
    ui.fill(rect(px - 9.0 - h, py - 6.0, 18.0 + 2.0 * h, 12.0), 6.0, if shown_on { s.accent } else { s.ink3 });
    if q.held && ui.inp.down { let v = (((g.cy() - ui.inp.mouse.1) / (g.h * 0.5) * span).clamp(-span, span) * 5.0).round() / 5.0; let v = if v.abs() < 0.35 { 0.0 } else { v as f64 }; if v != st.set.preamp { st.set.preamp = v; changed = true; } }
    if q.double { st.set.preamp = 0.0; changed = true; }
    ui.text_c(px, g.b() + 7.0, "Preamp", style(Face::Medium, 11.0), s.ink3);
    if let Some(v) = ui.num(id("eq-pren", 0), rect(c.x + 10.0, g.y - 32.0, 60.0, 26.0), st.set.preamp, &if st.set.preamp == 0.0 { "0.0".into() } else { format!("{:+.1}", st.set.preamp) }, 0.1, false) { st.set.preamp = (v.clamp(-20.0, 12.0) * 10.0).round() / 10.0; changed = true; }
    for d in [-12.0, -6.0, 0.0, 6.0, 12.0f32] { let k = if d == 0.0 { 0.18 } else { 0.06 }; ui.fill(rect(g.x, gy(d), g.w, 1.0), 0.0, a(s.ink, k)); ui.text_r(g.x - 10.0, gy(d) - 7.6, &if d == 0.0 { "0".into() } else { format!("{d:+.0}") }, MONO, s.ink3); }
    for (f, l) in [(30.0, "30"), (60.0, "60"), (125.0, "125"), (250.0, "250"), (500.0, "500"), (1000.0, "1k"), (2000.0, "2k"), (4000.0, "4k"), (8000.0, "8k"), (16000.0, "16k")] { let x = fx(f); ui.fill(rect(x, g.y, 1.0, g.h), 0.0, a(s.ink, 0.05)); ui.text_c(x, g.b() + 7.0, l, MONO, s.ink3); }
    // Live spectrum behind the curve.
    let nb = 110;
    let nyq = 20_000f32.min(st.engine.now().rate.max(8000) as f32 * 0.48);
    for i in 0..nb { let f = (i as f32 + 0.5) / nb as f32; let hz = lo * (hi / lo).powf(f); let u = (hz / 28.0).ln() / (nyq / 28.0).ln(); if !(0.0..1.0).contains(&u) { continue; } let v = st.listen.spec[(u * 255.0) as usize]; let h = v * g.h * 0.9; let w = g.w / nb as f32; ui.grad(rect(g.x + f * g.w - w / 2.0, g.b() - h, w - 2.0, h), 2.0, a(s.ink, 0.16), a(s.ink, 0.03)); }
    // Response: left and right separately once they differ.
    let bands = st.set.eq_bands();
    let n = 220;
    let split = st.set.bands.iter().any(|b| b.on && b.ch != 0);
    let curve = |keep: &dyn Fn(usize) -> bool| -> Vec<(f32, f32)> { let v: Vec<eq::Band> = bands.iter().enumerate().filter(|(i, _)| keep(*i)).map(|x| *x.1).collect(); (0..=n).map(|i| { let f = i as f32 / n as f32; let hz = lo * (hi / lo).powf(f); (g.x + f * g.w, gy(eq::response_db(&v, hz as f64, 96_000.0) as f32).clamp(g.y, g.b())) }).collect() };
    let chs: Vec<u8> = st.set.bands.iter().map(|b| b.ch).collect();
    let lit = { let mut c = mix(s.bg, s.accent, on); c[3] = 1.0; c };
    ui.push_clip(g.pad(-2.0, -4.0, -2.0, -4.0), 0.0);
    // The chosen band on its own, filled, so its share of the curve can be seen.
    if let Some(i) = st.band.filter(|i| *i < rowsn) { for p in curve(&|k| k == i).windows(2) { let (y0, y1) = (p[0].1.min(gy(0.0)), p[0].1.max(gy(0.0))); ui.fill(rect(p[0].0, y0, p[1].0 - p[0].0 + 0.3, y1 - y0), 0.0, a(s.accent, 0.16 * on)); } }
    let mut sets: Vec<(Vec<(f32, f32)>, [f32; 4])> = vec![(curve(&|k| matches!(chs[k], 0 | 1 | 3)), lit)];
    if split { sets.push((curve(&|k| matches!(chs[k], 0 | 2 | 3)), a(s.ink, 0.75 * on))); }
    for (pts, col) in &sets { for p in pts.windows(2) { ui.line(p[0], p[1], 2.4, *col, *col, 0.0, 0.0); } }
    ui.pop_clip();
    if split { ui.text(g.x + 10.0, g.y + 6.0, "Left", style(Face::Semi, 11.0), lit); ui.text(g.x + 42.0, g.y + 6.0, "Right", style(Face::Semi, 11.0), s.ink); }
    // Handles
    let bg = ui.touch(id("eq-bg", 0), g);
    let mut over = None;
    for i in 0..st.set.bands.len() {
        let b = st.set.bands[i];
        let flat = matches!(b.kind, 3..=6);
        let p = (fx(b.freq as f32), if flat { gy(0.0) } else { gy((b.gain as f32).clamp(-span, span)) });
        let k = id("eq-h", i as u64);
        let q = ui.button(k, rect(p.0 - 14.0, p.1 - 14.0, 28.0, 28.0));
        if q.hover { over = Some(i); }
        let h = ui.on(k ^ 1, q.hover || q.held || st.band == Some(i));
        if q.held && ui.inp.down {
            if ui.inp.pressed { st.band = Some(i); }
            let m = ui.inp.mouse;
            if (m.0 - p.0).abs() + (m.1 - p.1).abs() > 0.5 && !ui.inp.pressed { let b = &mut st.set.bands[i]; b.freq = xf(m.0) as f64; if !flat { b.gain = ((((g.cy() - m.1) / (g.h * 0.5) * span).clamp(-span, span)) * 10.0).round() as f64 / 10.0; if b.gain.abs() < 0.25 { b.gain = 0.0; } } b.on = true; changed = true; }
        }
        if q.double { st.set.bands.remove(i); st.band = None; changed = true; break; }
        if q.right { st.band = Some(i); st.menu = Some(Menu::Pick { what: Pick::BandKind(i), at: ui.inp.mouse, items: KINDS.iter().map(|k| k.1.to_string()).collect(), sel: Some(b.kind as usize) }); }
        let d = 13.0 + 5.0 * h;
        ui.fill(rect(p.0 - d, p.1 - d, d * 2.0, d * 2.0), d, a(s.accent, 0.14 * h));
        ui.fill(rect(p.0 - 8.0, p.1 - 8.0, 16.0, 16.0), 8.0, if b.on { s.accent } else { s.ink3 });
        ui.text_c(p.0, p.1 - 6.4, &(i + 1).to_string(), style(Face::Mono, 9.5), s.on_accent);
    }
    let room = st.set.bands.len() < eq::MAX_BANDS;
    if bg.double && over.is_none() && !changed && room { let m = ui.inp.mouse; st.set.bands.push(BandSet { on: true, kind: 0, freq: xf(m.0) as f64, gain: ((g.cy() - m.1) / (g.h * 0.5) * span) as f64, q: 1.0, ch: 0 }); st.band = Some(st.set.bands.len() - 1); changed = true; }
    let nq = ui.inp.notch.1 * 0.12 + ui.inp.scroll.1 * 0.006;
    if let (Some(i), true) = (over, nq != 0.0) { let b = &mut st.set.bands[i]; b.q = (b.q * (1.0 + nq as f64)).clamp(0.1, 20.0); changed = true; }
    // Presets, the listener's own, and files
    let mut x = c.x + 22.0;
    let py = g.b() + 36.0;
    for (i, p) in PRESETS.iter().enumerate() { let (hit, w) = ui.chip(id("eqp", i as u64), x, py, p, st.set.eq_name == *p); if hit { st.set.bands = preset(p); st.set.preamp = 0.0; st.set.eq_name = p.to_string(); st.band = None; if i > 0 { st.set.eq_on = true; } st.dsp_changed(); } x += w + 6.0; }
    let mut act = None;
    for (i, (n, ..)) in st.set.my_presets.clone().iter().enumerate() { if x > c.r() - 220.0 { break; } let z = ui.t.fit(n, style(Face::Medium, 12.0), 120.0); let _ = z; let k = id("eqm", i as u64); let (hit, w) = ui.chip(k, x, py, n, st.set.eq_name == *n); if hit { act = Some((i, false)); } if ui.touch(k ^ 9, rect(x, py, w, 28.0)).right { act = Some((i, true)); } x += w + 6.0; }
    match act { Some((i, false)) => { let (n, pre, b) = st.set.my_presets[i].clone(); st.set.bands = b; st.set.preamp = pre; st.set.eq_name = n; st.set.eq_on = true; st.band = None; st.dsp_changed(); } Some((i, true)) => { let n = st.set.my_presets.remove(i).0; st.toast(format!("Removed the preset {n}"), false); st.save_soon(); } None => {} }
    let hw = ui.t.width("Prevent clipping", BODY);
    if x + hw + 90.0 < c.r() { ui.text(c.r() - 76.0 - hw, py + 5.5, "Prevent clipping", BODY, s.ink2); if ui.toggle(id("eq-head", 0), c.r() - 64.0, py + 2.0, st.set.headroom) { st.set.headroom = !st.set.headroom; st.dsp_changed(); } }
    // Every band in numbers
    let ty = py + 52.0;
    let w0 = c.w - 44.0;
    let cols = [0.0, 0.085, 0.27, 0.43, 0.59, 0.73, 0.90];
    let at = |i: usize| c.x + 22.0 + w0 * cols[i];
    for (i, l) in ["Band", "Type", "Frequency", "Gain", "Width (Q)", "Channel"].iter().enumerate() { ui.text(at(i) + if i > 0 { 12.0 } else { 0.0 }, ty, l, style(Face::Medium, 11.5), s.ink3); }
    let mut gone = None;
    for i in 0..st.set.bands.len() {
        let ry = ty + 24.0 + i as f32 * 38.0;
        let b = st.set.bands[i];
        let line = rect(c.x + 12.0, ry - 2.0, c.w - 24.0, 36.0);
        if !ui.visible(line) { continue; }
        let z = ui.touch(id("bl", i as u64), line);
        if st.band == Some(i) { ui.fill(line, 10.0, a(s.ink, 0.05)); }
        if z.hover && ui.inp.pressed { st.band = Some(i); }
        let dot = rect(at(0) - 4.0, ry + 3.0, 26.0, 26.0);
        let q = ui.button(id("bon", i as u64), dot);
        ui.fill(dot, 13.0, if b.on { s.accent } else { a(s.ink, 0.10 + if q.hover { 0.08 } else { 0.0 }) });
        ui.text_c(dot.cx(), dot.y + 6.0, &(i + 1).to_string(), style(Face::Mono, 11.0), if b.on { s.on_accent } else { s.ink3 });
        if q.clicked { st.set.bands[i].on = !b.on; changed = true; }
        if ui.chip(id("bk", i as u64), at(1), ry + 2.0, KINDS[b.kind as usize % KINDS.len()].1, false).0 { st.band = Some(i); st.menu = Some(Menu::Pick { what: Pick::BandKind(i), at: ui.inp.mouse, items: KINDS.iter().map(|k| k.1.to_string()).collect(), sel: Some(b.kind as usize) }); }
        let nw = |i: usize| w0 * (cols[i + 1] - cols[i]) - 14.0;
        if let Some(v) = ui.num(id("bf", i as u64), rect(at(2), ry + 2.0, nw(2), 28.0), b.freq, &if b.freq >= 1000.0 { format!("{:.2} kHz", b.freq / 1000.0) } else { format!("{:.0} Hz", b.freq) }, 1.0, true) { st.set.bands[i].freq = v.clamp(20.0, 20_000.0); changed = true; }
        if !matches!(b.kind, 3..=6) { if let Some(v) = ui.num(id("bg", i as u64), rect(at(3), ry + 2.0, nw(3), 28.0), b.gain, &format!("{:+.1} dB", b.gain), 0.1, false) { st.set.bands[i].gain = (v.clamp(-24.0, 24.0) * 10.0).round() / 10.0; changed = true; } } else { ui.text(at(3) + 12.0, ry + 8.0, "–", BODY, s.ink3); }
        if let Some(v) = ui.num(id("bq", i as u64), rect(at(4), ry + 2.0, nw(4), 28.0), b.q, &format!("{:.2}", b.q), 0.02, true) { st.set.bands[i].q = v.clamp(0.1, 20.0); changed = true; }
        if ui.chip(id("bc", i as u64), at(5), ry + 2.0, CHANNELS[b.ch as usize % 5], b.ch != 0).0 { st.band = Some(i); st.menu = Some(Menu::Pick { what: Pick::BandCh(i), at: ui.inp.mouse, items: CHANNELS.iter().map(|k| k.to_string()).collect(), sel: Some(b.ch as usize) }); }
        if ui.icon_button(id("bx", i as u64), Icon::Close, c.r() - 34.0, ry + 16.0, 13.0, false) { gone = Some(i); }
    }
    if let Some(i) = gone { st.set.bands.remove(i); st.band = None; changed = true; }
    if changed { if !st.set.my_presets.iter().any(|p| p.0 == st.set.eq_name && p.1 == st.set.preamp && p.2 == st.set.bands) { st.set.eq_name = "Custom".into(); } st.dsp_changed(); }
    // Actions under the table
    let y1 = c.b() + 14.0;
    let mut x = c.x;
    let (hit, w) = ui.pill(id("eq-add", 0), x, y1, Some(Icon::Plus), "Add a band", true);
    if hit && room { let f = [60.0, 150.0, 400.0, 1000.0, 2500.0, 6000.0, 12000.0].into_iter().max_by(|a: &f64, b: &f64| { let d = |f: f64| st.set.bands.iter().map(|b| (b.freq / f).ln().abs()).fold(9.0, f64::min); d(*a).total_cmp(&d(*b)) }).unwrap(); st.set.bands.push(BandSet { on: true, kind: 0, freq: f, gain: 0.0, q: 1.0, ch: 0 }); st.band = Some(st.set.bands.len() - 1); st.set.eq_name = "Custom".into(); st.dsp_changed(); }
    x += w + 10.0;
    let (hit, w) = ui.pill(id("eq-save", 0), x, y1, Some(Icon::Save), "Save as my preset", false);
    if hit { let n = (1..).map(|i| format!("Mine {i}")).find(|n| !st.set.my_presets.iter().any(|p| p.0 == *n)).unwrap(); st.set.my_presets.push((n.clone(), st.set.preamp, st.set.bands.clone())); st.set.eq_name = n; st.save_soon(); st.toast("Preset saved. Right-click it to remove it.", false); }
    x += w + 10.0;
    let (hit, w) = ui.pill(id("eq-imp", 0), x, y1, None, "Import", false); if hit { cmd.push(WinCmd::ImportEq); }
    x += w + 10.0;
    let (hit, w) = ui.pill(id("eq-exp", 0), x, y1, None, "Export", false); if hit { cmd.push(WinCmd::ExportEq); }
    x += w + 18.0;
    ui.text_in(x, y1 + 10.0, c.r() - x, "Drag a number, or click it and type. Import and export use the AutoEQ format.", BODY, s.ink3);
    c.h + 72.0
}
