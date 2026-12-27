//! Aural Overdrive: a player for people who care what happens to the samples.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod gfx;
mod listen;
mod more;
mod player;
#[cfg(target_os = "macos")]
mod haptics;
mod shots;
mod state;
mod ui;
mod views;

use gfx::Gfx;
use souvlaki::{MediaControlEvent as Mc, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use state::*;
use std::{sync::Arc, time::{Duration, Instant}};
use ui::{Cursor, Key, Ui};
use views::WinCmd;
use winit::{application::ApplicationHandler, dpi::{LogicalSize, PhysicalPosition}, event::*, event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy}, keyboard::{Key as WKey, ModifiersState, NamedKey}, window::{CursorIcon, Fullscreen, ResizeDirection, Window, WindowId}};

pub const NAME: &str = "Aural Overdrive";
pub enum Msg { Wake, Media(Mc) }

struct Live {
    // Field order matters: the surface goes before the window it draws to.
    surface: wgpu::Surface<'static>, conf: wgpu::SurfaceConfiguration, win: Arc<Window>, ui: Ui, st: State, media: Option<MediaControls>,
    last: Instant, focused: bool, hidden: bool, dirty: bool, mods: ModifiersState, click: (Instant, (f32, f32)), edge: Option<ResizeDirection>, shown: bool,
    said: (Option<u64>, bool, i64), devices_at: Instant, over: bool, /** the last frame was held back */ held: bool, mini: Option<Mini>, inst: wgpu::Instance, ask_mini: Option<bool>, /** open it once the main window has settled */ mini_soon: Option<Instant>,
}
/// The floating capsule. It shares the renderer, the text cache and the player with the main window.
struct Mini { surface: wgpu::Surface<'static>, conf: wgpu::SurfaceConfiguration, win: Arc<Window>, ctx: ui::Ctx, last: Instant, notch: views::mini::Notch, clear: bool, open: bool, anchor: views::mini::Anchor, /** top left of the open card */ to: (f64, f64), size: (f32, f32), at: (f64, f64), moved: Instant, click: (Instant, (f32, f32)), shown: bool }
struct App { proxy: EventLoopProxy<Msg>, live: Option<Live> }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--shots") { shots::run(args.get(i + 1).map(String::as_str).unwrap_or("shots"), args.get(i + 2).map(String::as_str)); return; }
    if args.iter().any(|a| a == "--version") { println!("{}", env!("CARGO_PKG_VERSION")); return; }
    // `--update` brings this copy up to date without opening a window.
    if args.iter().any(|a| a == "--update") { std::process::exit(match update_now() { Ok(s) => { println!("{s}"); 0 } Err(e) => { eprintln!("{e}"); 1 } }); }
    #[cfg(windows)]
    if !only_one(args.iter().any(|a| a == "--after-update")) { return; }
    ao_net::servers::install();
    std::thread::spawn(|| ao_net::servers::trim(4 << 30));
    let el = match EventLoop::<Msg>::with_user_event().build() { Ok(e) => e, Err(e) => return fatal(&e.to_string()) };
    let mut app = App { proxy: el.create_proxy(), live: None };
    if let Err(e) = el.run_app(&mut app) { fatal(&e.to_string()); }
}
fn update_now() -> Result<String, String> {
    use ao_net::update;
    let Some(r) = update::latest(&update::base(), more::REPO)? else { return Ok("Nothing has been published yet".into()) };
    if !update::newer(&r.version, env!("CARGO_PKG_VERSION")) { return Ok("You have the newest version".into()); }
    let d = ao_library::store::cache_dir().join("update"); std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    update::install(&update::download(r.file.as_ref().ok_or("This release has no file for this computer")?, &d, |_| {})?, false)?;
    Ok(format!("Version {} is being put in place", r.version))
}
/// One copy per library: a second start brings the first window forward. The installer looks for the fixed name.
#[cfg(windows)]
fn only_one(wait: bool) -> bool {
    use windows::{core::HSTRING, Win32::{Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS}, System::Threading::CreateMutexW, UI::WindowsAndMessaging::{FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE}}};
    let mine = HSTRING::from(format!("AuralOverdrivePlayer-{:x}", ao_library::hash(&ao_library::store::root_dir().to_string_lossy())));
    for n in 0.. {
        // SAFETY: plain Win32 calls with strings that outlive them. The handles are kept until the process ends.
        unsafe {
            let h = CreateMutexW(None, false, &mine);
            if GetLastError() != ERROR_ALREADY_EXISTS { std::mem::forget(h); let _ = CreateMutexW(None, false, &HSTRING::from("AuralOverdrivePlayer")).map(std::mem::forget); return true; }
            if let Ok(h) = h { let _ = CloseHandle(h); }
            if !wait || n > 60 { if let Ok(w) = FindWindowW(None, &HSTRING::from(NAME)) { if IsIconic(w).as_bool() { let _ = ShowWindow(w, SW_RESTORE); } let _ = SetForegroundWindow(w); } return false; }
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    true
}
fn fatal(s: &str) { eprintln!("{s}"); rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(NAME).set_description(format!("Aural Overdrive could not start.\n\n{s}")).show(); }

impl App {
    fn open(&mut self, el: &ActiveEventLoop) -> Result<Live, String> {
        let set: Settings = ao_library::store::load("settings.json");
        let mut a = Window::default_attributes().with_title(NAME).with_inner_size(LogicalSize::new(set.window.0.max(960.0), set.window.1.max(620.0))).with_min_inner_size(LogicalSize::new(960.0, 620.0)).with_visible(false);
        if let Ok(i) = image::load_from_memory(include_bytes!("../../../packaging/icon-512.png")) {
            let i = image::imageops::resize(&i.to_rgba8(), 64, 64, image::imageops::FilterType::Lanczos3);
            a = a.with_window_icon(winit::window::Icon::from_rgba(i.into_raw(), 64, 64).ok());
        }
        #[cfg(target_os = "macos")]
        { use winit::platform::macos::WindowAttributesExtMacOS; a = a.with_titlebar_transparent(true).with_fullsize_content_view(true).with_title_hidden(true); }
        #[cfg(windows)]
        { use winit::platform::windows::WindowAttributesExtWindows; a = a.with_decorations(false).with_undecorated_shadow(true); }
        let win = Arc::new(el.create_window(a).map_err(|e| e.to_string())?);
        // A window larger than its screen starts at the size that fits, in the middle.
        if let Some(m) = win.current_monitor().or_else(|| win.primary_monitor()) {
            let (s, w, at) = (m.size(), win.inner_size(), m.position());
            let bar = (90.0 * win.scale_factor()) as u32;
            if s.width > 0 && (w.width > s.width || w.height + bar > s.height) {
                let to = winit::dpi::PhysicalSize::new(w.width.min(s.width), w.height.min(s.height.saturating_sub(bar)));
                let _ = win.request_inner_size(to);
                win.set_outer_position(winit::dpi::PhysicalPosition::new(at.x + (s.width - to.width) as i32 / 2, at.y + bar as i32 / 3));
            }
        }
        let mut last = String::new();
        let mut made = None;
        // Direct3D 12 first on Windows; Vulkan and GL are there for older or unusual drivers.
        for b in if cfg!(windows) { vec![wgpu::Backends::DX12, wgpu::Backends::VULKAN, wgpu::Backends::GL] } else { vec![wgpu::Backends::PRIMARY] } {
            let inst = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: b, ..Default::default() });
            let s = match inst.create_surface(win.clone()) { Ok(s) => s, Err(e) => { last = e.to_string(); continue; } };
            match Gfx::new(&inst, Some(&s)) { Ok(g) => { made = Some((s, g, inst)); break; } Err(e) => last = e }
        }
        let (surface, g, inst) = made.ok_or(last)?;
        let sz = win.inner_size();
        let conf = wgpu::SurfaceConfiguration { usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format: gfx::FMT, width: sz.width.max(1), height: sz.height.max(1), present_mode: wgpu::PresentMode::AutoVsync, desired_maximum_frame_latency: 2, alpha_mode: wgpu::CompositeAlphaMode::Auto, view_formats: vec![] };
        surface.configure(&g.device, &conf);
        let p = self.proxy.clone();
        let mut st = State::new(ao_engine::Engine::new, Arc::new(move || { let _ = p.send_event(Msg::Wake); }));
        st.scan();
        if std::env::args().any(|a| a == "--play") && st.now.is_some() { st.toggle(); }
        let st_notch = (cfg!(target_os = "macos") && st.set.notch) || std::env::args().any(|a| a == "--mini");
        let mut media = MediaControls::new(PlatformConfig { display_name: NAME, dbus_name: "aural_overdrive", hwnd: hwnd(&win) }).ok();
        let p = self.proxy.clone();
        if let Some(m) = &mut media { let _ = m.attach(move |e| { let _ = p.send_event(Msg::Media(e)); }); }
        Ok(Live { surface, conf, win, ui: Ui::new(g), st, media, last: Instant::now(), focused: true, hidden: false, dirty: true, mods: Default::default(), click: (Instant::now() - Duration::from_secs(9), (0.0, 0.0)), edge: None, shown: false, said: (None, false, -1), devices_at: Instant::now(), over: false, held: false, mini: None, inst, ask_mini: None, mini_soon: st_notch.then(Instant::now) })
    }
}
#[cfg(windows)]
fn hwnd(w: &Window) -> Option<*mut std::ffi::c_void> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match w.window_handle().ok()?.as_raw() { RawWindowHandle::Win32(h) => Some(h.hwnd.get() as *mut _), _ => None }
}
#[cfg(not(windows))]
fn hwnd(_: &Window) -> Option<*mut std::ffi::c_void> { None }

impl ApplicationHandler<Msg> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_some() { return; }
        match self.open(el) { Ok(l) => { l.win.request_redraw(); self.live = Some(l); } Err(e) => { fatal(&e); el.exit(); } }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, m: Msg) {
        let Some(l) = &mut self.live else { return };
        if let Msg::Media(e) = m { l.media(e); }
        l.touch();
    }
    fn window_event(&mut self, el: &ActiveEventLoop, w: WindowId, e: WindowEvent) {
        let Some(l) = &mut self.live else { return };
        if w != l.win.id() { if l.mini.as_ref().is_some_and(|m| m.win.id() == w) { l.mini_event(e); } return; }
        match e {
            WindowEvent::CloseRequested => { el.exit(); return; }
            WindowEvent::RedrawRequested => { if l.frame() { el.exit(); } return; }
            other => l.input(other),
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(l) = &mut self.live else { return };
        if l.mini_soon.is_some_and(|t| t.elapsed().as_millis() > 1200) { l.mini_soon = None; if l.mini.is_none() { l.ask_mini = Some(true); } }
        // Windows can only be made from inside the event loop, so requests wait for this moment.
        match l.ask_mini.take() { Some(true) if l.mini.is_none() => l.mini_open(el), Some(false) => l.mini_close(), _ => {} }
        if l.st.more.quit { el.exit(); return; }
        // Windows never asks a hidden window to draw, and AO's windows stay hidden until they have something to show.
        if cfg!(windows) {
            if !l.shown && !l.hidden && l.frame() { el.exit(); return; }
            if l.mini.as_ref().is_some_and(|m| !m.shown) { l.mini_frame(); }
        }
        let mut soon = None;
        if let Some(m) = &l.mini {
            let gap = Duration::from_millis(if m.ctx.moving { 12 } else if l.st.playing() { 33 } else { 250 });
            if m.last.elapsed() >= gap { m.win.request_redraw(); }
            soon = Some(Instant::now() + gap);
        }
        let since = l.last.elapsed();
        // Full rate in front, 30 fps behind other windows, and no drawing at all when nothing moves or shows.
        let gap = if l.hidden { Duration::from_millis(500) } else if l.dirty { Duration::ZERO } else if l.ui.moving { if l.focused { Duration::ZERO } else { Duration::from_millis(33) } } else if l.st.playing() || l.st.needs_wake() { Duration::from_millis(250) } else { Duration::from_secs(2) };
        let cap = |t: Instant| ControlFlow::WaitUntil(soon.map_or(t, |s| s.min(t)));
        if since >= gap { if l.hidden { l.background(); } else { l.win.request_redraw(); } el.set_control_flow(cap(Instant::now() + gap.max(Duration::from_millis(50)))); }
        else { el.set_control_flow(cap(l.last + gap)); }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        // Dropping the engine hands the audio device back exactly as it was.
        if let Some(mut l) = self.live.take() { l.st.leave(); }
    }
}

impl Live {
    fn touch(&mut self) { self.dirty = true; if !self.hidden { self.win.request_redraw(); } }
    fn background(&mut self) { self.last = Instant::now(); self.ui.g.rest(); if self.mini.is_none() { self.st.pump(&mut self.ui.g); } self.tell(); }
    /// Physical pixels per logical one, with the listener's own size on top, never so large that the layout breaks.
    fn scale(&self) -> f32 { let sf = self.win.scale_factor() as f32; (sf * self.st.set.ui_scale.clamp(0.7, 1.6)).min((self.conf.width as f32 / 940.0).max(sf * 0.7)).min((self.conf.height as f32 / 600.0).max(sf * 0.7)) }

    fn mini_open(&mut self, el: &ActiveEventLoop) {
        let k = self.scale();
        let notch = if cfg!(target_os = "macos") && self.st.set.notch { notch_of(&self.win, k) } else { Default::default() };
        let clear = cfg!(target_os = "macos") && std::env::var_os("AO_SOLID_MINI").is_none();
        let size = mini_size(notch, clear, false);
        let mon = self.win.current_monitor().or_else(|| el.primary_monitor());
        let (mp, ms) = mon.map(|m| (m.position(), m.size())).unwrap_or((PhysicalPosition::new(0, 0), winit::dpi::PhysicalSize::new(1440, 900)));
        let (pw, ph) = ((size.0 * k) as f64, (size.1 * k) as f64);
        let home = (mp.x as f64 + ms.width as f64 - pw - 28.0 * k as f64, mp.y as f64 + ms.height as f64 - ph - 96.0 * k as f64);
        // A remembered place counts only while it is still on a screen.
        let at = if notch.on { (mp.x as f64 + (ms.width as f64 - pw) / 2.0, mp.y as f64) } else { self.st.set.mini_at.filter(|p| el.available_monitors().any(|m| { let (o, s) = (m.position(), m.size()); p.0 + 60.0 > o.x as f64 && p.0 + 60.0 < o.x as f64 + s.width as f64 && p.1 + 10.0 > o.y as f64 && p.1 + 30.0 < o.y as f64 + s.height as f64 })).unwrap_or(home) };
        let mut a = Window::default_attributes().with_title("Aural Overdrive Mini").with_decorations(false).with_resizable(false).with_transparent(clear).with_visible(false).with_active(false).with_window_level(winit::window::WindowLevel::AlwaysOnTop).with_inner_size(winit::dpi::PhysicalSize::new(pw as u32, ph as u32)).with_position(PhysicalPosition::new(at.0, at.1));
        #[cfg(target_os = "macos")]
        { use winit::platform::macos::WindowAttributesExtMacOS; a = a.with_has_shadow(false).with_accepts_first_mouse(true); }
        #[cfg(windows)]
        { use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows}; a = a.with_skip_taskbar(true).with_corner_preference(CornerPreference::Round).with_undecorated_shadow(true); }
        a = a.with_enabled_buttons(winit::window::WindowButtons::empty());
        let made = el.create_window(a).map_err(|e| e.to_string()).and_then(|w| { let w = Arc::new(w); self.inst.create_surface(w.clone()).map(|s| (w, s)).map_err(|e| e.to_string()) });
        let (win, surface) = match made { Ok(x) => x, Err(e) => { self.st.toast(format!("The mini player could not open: {e}"), true); return; } };
        let s = win.inner_size();
        let caps = &self.conf;
        let conf = wgpu::SurfaceConfiguration { width: s.width.max(1), height: s.height.max(1), alpha_mode: if clear { wgpu::CompositeAlphaMode::PostMultiplied } else { wgpu::CompositeAlphaMode::Auto }, ..caps.clone() };
        surface.configure(&self.ui.g.device, &conf);
        if notch.on { pin(&win); }
        self.mini = Some(Mini { surface, conf, win, ctx: { let mut c = ui::Ctx::default(); c.inp.mouse = (-100.0, -100.0); c }, last: Instant::now(), notch, clear, open: false, anchor: Default::default(), to: at, size, at, moved: Instant::now(), click: (Instant::now() - Duration::from_secs(9), (0.0, 0.0)), shown: false });
        self.st.more.mini = true;
        // The capsule stands in for the window, except in the notch, where both have their place.
        if let Some(m) = &self.mini { m.win.request_redraw(); }
    }
    fn mini_close(&mut self) {
        let Some(m) = self.mini.take() else { return };
        self.st.more.mini = false;
        m.win.set_visible(false);
        drop(m);
        self.win.set_visible(true); self.win.set_minimized(false); self.win.focus_window(); self.hidden = false; self.touch();
    }
    fn mini_event(&mut self, e: WindowEvent) {
        let k = self.scale();
        let Some(m) = &mut self.mini else { return };
        let i = &mut m.ctx.inp;
        match e {
            WindowEvent::RedrawRequested => { self.mini_frame(); return; }
            WindowEvent::CloseRequested => { self.mini_close(); return; }
            WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => { (m.conf.width, m.conf.height) = (s.width, s.height); m.surface.configure(&self.ui.g.device, &m.conf); }
            WindowEvent::Moved(p) => if !m.notch.on && m.shown && m.moved.elapsed().as_millis() > 500 {
                // Remember where the closed capsule belongs, even when the open card is what was dragged.
                let c = mini_size(m.notch, m.clear, false);
                let (dx, dy) = if m.open { (((m.size.0 - c.0) / 2.0 + m.anchor.dx) * k, if m.anchor.up { (m.size.1 - c.1) * k } else { 0.0 }) } else { (0.0, 0.0) };
                if m.open { m.to = (p.x as f64, p.y as f64); }
                m.at = (p.x as f64 + dx as f64, p.y as f64 + dy as f64);
                self.st.set.mini_at = Some(m.at); self.st.save_soon();
            },
            WindowEvent::CursorMoved { position, .. } => i.mouse = (position.x as f32 / k, position.y as f32 / k),
            WindowEvent::CursorLeft { .. } => if !i.down { i.mouse = (-100.0, -100.0); },
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => if state == ElementState::Pressed {
                i.double = m.click.0.elapsed().as_millis() < 380 && (m.click.1.0 - i.mouse.0).abs() + (m.click.1.1 - i.mouse.1).abs() < 6.0;
                m.click = (Instant::now(), i.mouse); i.down = true; i.pressed = true;
            } else { i.released = i.down; i.down = false; },
            WindowEvent::MouseWheel { delta, .. } => match delta { MouseScrollDelta::LineDelta(_, y) => i.notch.1 += y, MouseScrollDelta::PixelDelta(p) => i.scroll.1 += p.y as f32 / k },
            _ => return,
        }
        m.win.request_redraw();
    }
    fn mini_frame(&mut self) {
        let k = self.scale();
        let mut again = false;
        let mut resize: Option<((f64, f64), (f64, f64), (f32, f32))> = None;
        // When the main window is not drawing, listening falls to the capsule.
        let alone = self.hidden;
        if alone { self.st.pump(&mut self.ui.g); }
        let Some(m) = &mut self.mini else { return };
        let dt = m.last.elapsed().as_secs_f32();
        m.last = Instant::now();
        if alone { self.st.now_pal(); let g = &self.ui.g; self.st.listen.update(&self.st.engine, g, dt); }
        // For testing without a hand on the mouse: the pointer comes and goes by itself.
        if std::env::var_os("AO_MINI_DEMO").is_some() { let c = mini_size(m.notch, m.clear, false); m.ctx.inp.mouse = if m.ctx.at() % 2.0 < 1.0 { (m.conf.width as f32 / k / 2.0 + m.anchor.dx, if m.anchor.up { m.conf.height as f32 / k - c.1 / 2.0 } else { c.1 / 2.0 }) } else { (-100.0, -100.0) }; }
        self.ui.swap(&mut m.ctx);
        self.ui.begin(m.conf.width as f32 / k, m.conf.height as f32 / k, k, dt);
        let (f, cmds, open) = views::mini::draw(&mut self.ui, &mut self.st, m.notch, m.clear, m.anchor);
        let grow = self.ui.anim_now(ui::id("mini-open", 0)).clamp(0.0, 1.0);
        self.ui.end();
        let want = std::mem::take(&mut self.ui.wants);
        self.st.want_art(want);
        if let Ok(t) = m.surface.get_current_texture() { let v = t.texture.create_view(&Default::default()); self.ui.g.render_bare(&v, &f, &self.ui.dl); m.win.pre_present_notify(); t.present(); } else { m.surface.configure(&self.ui.g.device, &m.conf); }
        self.ui.swap(&mut m.ctx);
        if std::env::var_os("AO_MINI_DEMO").is_some() {
            // Where the capsule's near edge really is on the screen; it must hold still to the pixel.
            let p = m.win.outer_position().unwrap_or_default();
            let b = self.st.more.mini_at;
            println!("MINI {grow:.3} win {}x{} edge {:.1} mid {:.1}", m.conf.width, m.conf.height, p.y as f32 + if m.anchor.up { b.y + b.h } else { b.y } * k, p.x as f32 + b.cx() * k);
        }
        if !m.shown { m.shown = true; m.win.set_visible(true); if m.notch.on { pin(&m.win); } else { if self.win.fullscreen().is_some() { self.win.set_fullscreen(None); } self.win.set_visible(false); self.hidden = true; } }
        if open != m.open {
            m.open = open;
            let s = mini_size(m.notch, m.clear, open);
            let old = std::mem::replace(&mut m.size, s);
            let p = m.win.outer_position().map(|p| (p.x as f64, p.y as f64)).unwrap_or(m.at);
            let (dw, dh) = (((s.0 - old.0) * k) as f64, ((s.1 - old.1) * k) as f64);
            let to = if m.notch.on { (p.0 - dw / 2.0, p.1) } else if !open { m.anchor = Default::default(); m.at } else {
                // Grow about the middle, kept on the screen, and upwards when there is no room below.
                m.at = p;
                let mut to = (p.0 - dw / 2.0, p.1);
                if let Some(mon) = m.win.current_monitor() {
                    let (o, z) = (mon.position(), mon.size());
                    to.0 = to.0.clamp(o.x as f64, (o.x as f64 + z.width as f64 - (s.0 * k) as f64).max(o.x as f64));
                    m.anchor.up = p.1 + (s.1 * k) as f64 > o.y as f64 + z.height as f64 - 8.0;
                    if m.anchor.up { to.1 = p.1 - dh; }
                }
                m.anchor.dx = ((p.0 - dw / 2.0 - to.0) / k as f64) as f32;
                to
            };
            m.ctx.inp.mouse.0 += (p.0 - to.0) as f32 / k; m.ctx.inp.mouse.1 += (p.1 - to.1) as f32 / k;
            if open { m.to = to; }
            if m.clear { resize = Some((p, to, s)); }
        }
        // Where the window cannot be clear it is the capsule, so its edges follow the motion frame by frame.
        if !m.clear {
            let (a, b) = views::mini::sizes(m.notch);
            let s = (a.0 + (b.0 - a.0) * grow, a.1 + (b.1 - a.1) * grow);
            let g = grow as f64;
            if (s.0 - m.conf.width as f32 / k).abs() * k >= 1.0 || (s.1 - m.conf.height as f32 / k).abs() * k >= 1.0 { let p = m.win.outer_position().map(|p| (p.x as f64, p.y as f64)).unwrap_or(m.at); resize = Some((p, (m.at.0 + (m.to.0 - m.at.0) * g, m.at.1 + (m.to.1 - m.at.1) * g), s)); }
        }
        if let Some((p, to, s)) = resize {
            m.moved = Instant::now();
            place_mini(&m.win, p, to, (s.0 * k, s.1 * k), m.anchor);
            // Draw the new size at once: until then the window would show the old picture.
            let z = m.win.inner_size();
            if z.width > 0 && z.height > 0 { (m.conf.width, m.conf.height) = (z.width, z.height); m.surface.configure(&self.ui.g.device, &m.conf); }
            again = m.clear;
        }
        for c in cmds { match c {
            views::mini::MiniCmd::Drag => if let Some(m) = &mut self.mini { m.ctx.inp.down = false; let _ = m.win.drag_window(); },
            views::mini::MiniCmd::Main => { if self.mini.as_ref().is_some_and(|m| m.notch.on) { self.win.set_visible(true); self.win.set_minimized(false); self.win.focus_window(); self.hidden = false; self.touch(); } else { self.ask_mini = Some(false); } }
            views::mini::MiniCmd::Close => { if self.mini.as_ref().is_some_and(|m| m.notch.on) { self.st.set.notch = false; self.st.save_soon(); } self.ask_mini = Some(false); }
        } }
        if alone { self.tell(); }
        if again { self.mini_frame(); }
    }

    fn media(&mut self, e: Mc) {
        let st = &mut self.st;
        let n = st.engine.now();
        match e {
            Mc::Play => if !st.playing() { st.toggle(); }, Mc::Pause => if st.playing() { st.toggle(); }, Mc::Toggle => st.toggle(),
            Mc::Next => st.next(), Mc::Previous => st.prev(), Mc::Stop => st.engine.stop(),
            Mc::Seek(d) => st.engine.seek((n.secs + if d == SeekDirection::Forward { 10.0 } else { -10.0 }).max(0.0)),
            Mc::SeekBy(d, t) => { let t = t.as_secs_f64(); st.engine.seek((n.secs + if d == SeekDirection::Forward { t } else { -t }).max(0.0)); }
            Mc::SetPosition(p) => st.engine.seek(p.0.as_secs_f64()), Mc::SetVolume(v) => st.volume(v as f32),
            Mc::Raise => { self.win.set_minimized(false); self.win.focus_window(); } _ => {}
        }
    }
    /// Keep the system's Now Playing panel and media keys in step.
    fn tell(&mut self) {
        let n = self.st.clock();
        let Some(m) = &mut self.media else { return };
        if self.st.now != self.said.0 {
            if let Some(t) = self.st.now.and_then(|i| self.st.lib.get(i)) {
                let art = ao_library::art::path(t.art).map(|p| { let p = p.to_string_lossy().to_string(); format!("file://{}", if cfg!(windows) { p } else { p.replace('%', "%25").replace(' ', "%20") }) });
                let _ = m.set_metadata(MediaMetadata { title: Some(&t.title), artist: Some(&ao_library::show_artists(&t.artist)), album: Some(&t.album), cover_url: art.as_deref(), duration: Some(Duration::from_secs_f64(t.secs.max(0.0))) });
                self.win.set_title(&format!("{}, {}", t.title, ao_library::show_artists(&t.artist)));
            }
            self.said = (self.st.now, self.said.1, -1);
        }
        // Players extrapolate from the last position, so only report changes and jumps.
        let p = n.state == ao_engine::PlayState::Playing;
        let drift = (n.secs - self.said.2 as f64 / 1000.0).abs();
        if p != self.said.1 || self.said.2 < 0 || drift > 5.0 {
            let at = Some(MediaPosition(Duration::from_secs_f64(n.secs.max(0.0))));
            let _ = m.set_playback(if self.st.now.is_none() { MediaPlayback::Stopped } else if p { MediaPlayback::Playing { progress: at } } else { MediaPlayback::Paused { progress: at } });
            self.said = (self.said.0, p, (n.secs * 1000.0) as i64);
        }
    }

    fn input(&mut self, e: WindowEvent) {
        let k = self.scale();
        let sf = self.win.scale_factor() as f32;
        let i = &mut self.ui.inp;
        match e {
            WindowEvent::Resized(s) => {
                if s.width == 0 || s.height == 0 { self.hidden = true; if self.st.set.mini_auto && self.mini.is_none() && self.st.now.is_some() { self.ask_mini = Some(true); } return; }
                self.hidden = false;
                (self.conf.width, self.conf.height) = (s.width, s.height);
                self.surface.configure(&self.ui.g.device, &self.conf);
                if !self.win.is_maximized() && self.win.fullscreen().is_none() && self.shown { self.st.set.window = (s.width as f32 / sf, s.height as f32 / sf); self.st.save_soon(); }
            }
            WindowEvent::CursorMoved { position, .. } => { let p: PhysicalPosition<f64> = position; i.mouse = (p.x as f32 / k, p.y as f32 / k); }
            WindowEvent::CursorLeft { .. } => if !i.down { i.mouse = (-100.0, -100.0); },
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => if state == ElementState::Pressed {
                if let Some(d) = self.edge { let _ = self.win.drag_resize_window(d); return; }
                let (t, p) = self.click;
                i.double = t.elapsed().as_millis() < 380 && (p.0 - i.mouse.0).abs() + (p.1 - i.mouse.1).abs() < 6.0;
                self.click = (if i.double { Instant::now() - Duration::from_secs(9) } else { Instant::now() }, i.mouse);
                i.down = true; i.pressed = true;
            } else { i.released = i.down; i.down = false; },
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => i.right = true,
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Back, .. } => { if self.st.open { self.st.open = false; } else { self.st.back(); } }
            WindowEvent::MouseWheel { delta, .. } => match delta { MouseScrollDelta::LineDelta(x, y) => { i.notch.0 += x; i.notch.1 += y; } MouseScrollDelta::PixelDelta(p) => { i.scroll.0 += p.x as f32 / k; i.scroll.1 += p.y as f32 / k; } },
            WindowEvent::ModifiersChanged(m) => { self.mods = m.state(); i.shift = self.mods.shift_key(); }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => self.key(event),
            WindowEvent::Focused(f) => { self.focused = f; if !f { i.down = false; } }
            WindowEvent::Occluded(o) => self.hidden = o || (self.mini.as_ref().is_some_and(|m| !m.notch.on)),
            WindowEvent::HoveredFile(_) => self.over = true,
            WindowEvent::HoveredFileCancelled => self.over = false,
            WindowEvent::DroppedFile(p) => {
                self.over = false;
                if p.is_dir() { self.st.add_folder(p); }
                else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt")) { eq_file(&p, &self.st.done_tx); }
                else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sofa")) { self.st.use_head(p); }
                else if p.extension().is_some_and(|e| ["m3u", "m3u8", "pls", "xspf", "json", "csv", "tsv"].iter().any(|x| e.eq_ignore_ascii_case(x))) { self.st.import_lists(vec![p]); }
                else { self.st.toast("Drop a folder to add it to your library", false); }
            }
            _ => return,
        }
        self.touch();
    }

    fn key(&mut self, e: KeyEvent) {
        let cmd = if cfg!(target_os = "macos") { self.mods.super_key() } else { self.mods.control_key() };
        let typing = self.ui.focus.is_some();
        let st = &mut self.st;
        let combo = combo(&e, self.mods);
        // Settings is waiting for a new shortcut.
        if let Some(a) = st.more.catch_key.clone() {
            let Some(c) = combo else { return };
            if c == "escape" { st.more.catch_key = None; return; }
            let c = if c == "backspace" { String::new() } else { c };
            // One shortcut, one action: whatever had it before lets go.
            if !c.is_empty() { for (o, ..) in more::ACTIONS { if o != a && st.key_for(o) == c { st.set.keys.insert(o.into(), String::new()); } } }
            st.set.keys.insert(a, c); st.more.catch_key = None; st.save_soon();
            return;
        }
        if typing {
            match &e.logical_key {
                WKey::Named(NamedKey::Escape) => self.ui.focus = None,
                WKey::Named(NamedKey::Backspace) => { if cmd { for _ in 0..200 { self.ui.inp.keys.push((Key::Back, false)); } } else { self.ui.inp.keys.push((Key::Back, false)); } }
                WKey::Named(NamedKey::Enter) => self.ui.inp.keys.push((Key::Enter, false)),
                WKey::Character(c) if cmd => if c.eq_ignore_ascii_case("v") { if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) { self.ui.inp.text.push_str(t.lines().next().unwrap_or("").trim()); } },
                _ => if let Some(t) = &e.text { self.ui.inp.text.extend(t.chars().filter(|c| !c.is_control())); }
            }
            return;
        }
        let Some(c) = combo else { return };
        match c.as_str() {
            "escape" => { if st.more.who { st.more.who = false; } else if st.menu.is_some() { st.menu = None; } else if st.more.edit_home { st.more.edit_home = false; } else if self.win.fullscreen().is_some() { self.win.set_fullscreen(None); } else if st.panel { st.panel = false; } else if st.open { st.open = false; } else { st.back(); } return; }
            "f11" => { self.fullscreen(); return; }
            "/" => { st.go(View::Search); self.ui.focus = Some(ui::id("find", 0)); return; }
            _ => {}
        }
        let Some(act) = more::ACTIONS.iter().map(|a| a.0).find(|a| st.key_for(a) == c) else { return };
        if e.repeat && !["fwd", "back5", "up", "down"].contains(&act) { return; }
        let now = st.clock();
        let player = |st: &mut State, m: usize| if st.open && st.set.stage == m { st.open = false; } else { st.open = st.now.is_some(); st.set.stage = m; };
        match act {
            "play" => st.toggle(), "next" => st.next(), "prev" => st.prev(),
            "fwd" => st.engine.seek((now.secs + 5.0).min(now.duration - 0.5).max(0.0)), "back5" => st.engine.seek((now.secs - 5.0).max(0.0)),
            "up" => { let v = (st.set.volume + 0.04).min(1.0); st.volume(v); } "down" => { let v = (st.set.volume - 0.04).max(0.0); st.volume(v); }
            "mute" => st.mute(), "shuffle" => st.set_shuffle(), "repeat" => st.cycle_repeat(), "like" => if let Some(i) = st.now { st.like(i); }, "queue" => st.panel = !st.panel,
            "player" => player(st, 0), "lyrics" => player(st, 1), "scopes" => player(st, 2), "info" => player(st, 3),
            "full" => self.fullscreen(), "mini" => self.ask_mini = Some(self.mini.is_none()),
            "home" => st.go(View::Listen), "library" => st.go(View::Library), "scope" => st.go(View::Scope), "sound" => st.go(View::Sound), "you" => st.go(View::You), "settings" => st.go(View::Settings),
            "find" => { st.go(View::Search); self.ui.focus = Some(ui::id("find", 0)); }
            "eq" => { st.set.eq_on = !st.set.eq_on; st.dsp_changed(); let on = st.set.eq_on; st.toast(if on { "Equalizer on" } else { "Equalizer off" }, false); }
            "scene" => { st.set.backdrop = true; st.set.scene = (st.set.scene + 1) % 10; st.save_soon(); let n = views::SCENES[st.set.scene]; st.toast(n, false); }
            _ => {}
        }
    }
    fn fullscreen(&self) { self.win.set_fullscreen(if self.win.fullscreen().is_some() { None } else { Some(Fullscreen::Borderless(None)) }); }

    /// Draw one frame. True means quit.
    fn frame(&mut self) -> bool {
        if self.hidden { return false; }
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        self.dirty = false;
        self.st.pump(&mut self.ui.g);
        if self.devices_at.elapsed().as_secs() > 5 && self.st.view == View::Sound { self.devices_at = Instant::now(); self.st.engine.refresh_devices(); }
        if self.st.set.notch != self.mini.as_ref().is_some_and(|m| m.notch.on) && cfg!(target_os = "macos") && self.mini.is_some() == !self.st.set.notch { self.ask_mini = Some(self.st.set.notch); }
        let k = self.scale();
        let (w, h) = (self.conf.width as f32 / k, self.conf.height as f32 / k);
        // Borderless on Windows: the outer few pixels resize.
        let m = self.ui.inp.mouse;
        self.edge = if cfg!(windows) && !self.win.is_maximized() && self.win.fullscreen().is_none() && !self.ui.inp.down { use ResizeDirection::*; let (l, r, t, b) = (m.0 < 5.0 && m.0 >= 0.0, m.0 > w - 5.0, m.1 < 5.0 && m.1 >= 0.0, m.1 > h - 5.0); match (l, r, t, b) { (true, _, true, _) => Some(NorthWest), (_, true, true, _) => Some(NorthEast), (true, _, _, true) => Some(SouthWest), (_, true, _, true) => Some(SouthEast), (true, ..) => Some(West), (_, true, ..) => Some(East), (_, _, true, _) => Some(North), (_, _, _, true) => Some(South), _ => None } } else { None };
        self.ui.begin(w, h, k, dt);
        let sheet = self.ui.g.atlas_epoch;
        let (f, cmds) = views::draw(&mut self.ui, &mut self.st);
        self.ui.end();
        let want = std::mem::take(&mut self.ui.wants);
        self.st.want_art(want);
        self.win.set_cursor(match self.edge { Some(d) => CursorIcon::from(d), None => match self.ui.cursor { Cursor::Arrow => CursorIcon::Default, Cursor::Hand => CursorIcon::Pointer, Cursor::Text => CursorIcon::Text } });
        // Letters placed before the sheet was changed point at nothing now: keep the last picture and draw again.
        self.held = !self.held && self.ui.g.atlas_epoch != sheet;
        if self.held { self.dirty = true; } else { match self.surface.get_current_texture() {
            Ok(t) => { let v = t.texture.create_view(&Default::default()); self.ui.g.render(&v, self.conf.width, self.conf.height, &f, &self.ui.dl); self.win.pre_present_notify(); t.present(); }
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => { self.surface.configure(&self.ui.g.device, &self.conf); self.dirty = true; }
            Err(wgpu::SurfaceError::OutOfMemory) => return true,
            Err(_) => {}
        } }
        #[cfg(debug_assertions)]
        if !self.shown && std::env::var_os("AO_DIALOG").is_some() { self.command(WinCmd::AddFolder); }
        if !self.shown { self.shown = true; self.win.set_visible(true); self.win.focus_window(); }
        self.tell();
        for c in cmds { if self.command(c) { return true; } }
        false
    }

    fn dialog(&self, title: &str) -> rfd::AsyncFileDialog { rfd::AsyncFileDialog::new().set_title(title).set_parent(&*self.win) }
    /// Wait for a dialog elsewhere and hand its answer to the player.
    fn save_to(&self, d: impl std::future::Future<Output = Option<rfd::FileHandle>> + Send + 'static, f: impl FnOnce(std::path::PathBuf) -> more::Net + Send + 'static) { let (tx, w) = (self.st.done_tx.clone(), self.st.wake.clone()); std::thread::spawn(move || if let Some(h) = pollster::block_on(d) { let _ = tx.send(Done::Net(f(h.path().to_path_buf()))); w(); }); }

    fn command(&mut self, c: WinCmd) -> bool {
        match c {
            WinCmd::Drag => { let _ = self.win.drag_window(); self.ui.inp.down = false; }
            WinCmd::Min => self.win.set_minimized(true),
            WinCmd::Max => { let m = self.win.is_maximized(); self.win.set_maximized(!m); }
            WinCmd::Close => return true,
            WinCmd::Fullscreen => self.fullscreen(),
            WinCmd::AddFolder => {
                // Dialogs open here and are awaited elsewhere, so music and drawing carry on underneath.
                let d = rfd::AsyncFileDialog::new().set_title("Choose your music folder").set_parent(&*self.win).pick_folder();
                let tx = self.st.done_tx.clone();
                std::thread::spawn(move || if let Some(f) = pollster::block_on(d) { let _ = tx.send(Done::Folder(f.path().to_path_buf())); });
            }
            WinCmd::ImportEq => {
                let d = rfd::AsyncFileDialog::new().set_title("Choose a parametric EQ file").add_filter("Parametric EQ", &["txt"]).set_parent(&*self.win).pick_file();
                let tx = self.st.done_tx.clone();
                std::thread::spawn(move || if let Some(f) = pollster::block_on(d) { eq_file(f.path(), &tx); });
            }
            WinCmd::Mini => self.ask_mini = Some(self.mini.is_none()),
            WinCmd::Update => if let Some(f) = &self.st.more.update_file { match ao_net::update::install(f, true) { Ok(()) => return true, Err(e) => { self.st.more.note_update = e; } } },
            WinCmd::ImportLists => { let d = self.dialog("Choose playlists").add_filter("Playlists", &["m3u", "m3u8", "pls", "xspf", "json", "csv", "tsv", "txt"]).pick_files(); let tx = self.st.done_tx.clone(); std::thread::spawn(move || if let Some(v) = pollster::block_on(d) { let r = v.iter().map(|f| (f.path().file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default(), ao_library::lists::read(f.path()))).collect(); let _ = tx.send(Done::Net(more::Net::Lists(r))); }); }
            WinCmd::ExportList(id) => { let n = self.st.user.playlists.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default(); let d = self.dialog("Save the playlist").set_file_name(format!("{}.m3u8", n.replace(['/', '\\', ':'], "-"))).add_filter("M3U8", &["m3u8"]).add_filter("XSPF", &["xspf"]).add_filter("CSV", &["csv"]).add_filter("JSON", &["json"]).save_file(); self.save_to(d, move |p| more::Net::SaveList(id, p)); }
            WinCmd::ExportEq => { let d = self.dialog("Save the equalizer").set_file_name(format!("{}.txt", self.st.set.eq_name.replace(['/', '\\', ':'], "-"))).add_filter("Parametric EQ", &["txt"]).save_file(); self.save_to(d, more::Net::SaveEq); }
            WinCmd::Backup => { let d = self.dialog("Save a backup").set_file_name("Aural Overdrive backup.json").add_filter("AO backup", &["json"]).save_file(); self.save_to(d, more::Net::Backup); }
            WinCmd::Restore => { let d = self.dialog("Choose a backup").add_filter("AO backup", &["json"]).pick_file(); self.save_to(d, more::Net::Restore); }
            WinCmd::Head => { let d = self.dialog("Choose a SOFA file").add_filter("Head measurements", &["sofa"]).pick_file(); self.save_to(d, |p| more::Net::Head(Ok(p))); }
            WinCmd::Avatar => { let d = self.dialog("Choose a picture").add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "gif"]).pick_file(); self.save_to(d, |p| more::Net::Avatar(std::fs::read(p).map(|b| ao_library::art::store(&b)).unwrap_or(0))); }
            WinCmd::Reveal(id) => if let Some(t) = self.st.lib.get(id) { reveal(&ao_net::download::local(&t.path).unwrap_or_else(|| t.path.clone())); },
            WinCmd::DownloadsTo => { let d = rfd::AsyncFileDialog::new().set_title("Choose where downloads go").set_parent(&*self.win).pick_folder(); self.save_to(d, more::Net::Place); }
        }
        false
    }
}

/// "mod+shift+x": what was pressed, without the case or symbol that Shift adds.
fn combo(e: &KeyEvent, m: ModifiersState) -> Option<String> {
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
    let base = match e.key_without_modifiers() {
        WKey::Named(n) => match n { NamedKey::Space => "space".into(), NamedKey::ArrowLeft => "left".into(), NamedKey::ArrowRight => "right".into(), NamedKey::ArrowUp => "up".into(), NamedKey::ArrowDown => "down".into(), NamedKey::Escape => "escape".into(), NamedKey::Backspace => "backspace".into(), NamedKey::Enter => "enter".into(), NamedKey::Tab => "tab".into(), NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::Super => return None, o => format!("{o:?}").to_lowercase() },
        WKey::Character(c) => c.to_lowercase(), _ => return None,
    };
    let cmd = if cfg!(target_os = "macos") { m.super_key() } else { m.control_key() };
    Some(format!("{}{}{}{base}", if cmd { "mod+" } else { "" }, if m.alt_key() { "alt+" } else { "" }, if m.shift_key() { "shift+" } else { "" }))
}
/// Window size for the capsule, with room for its shadow where the window can be clear.
fn mini_size(n: views::mini::Notch, clear: bool, open: bool) -> (f32, f32) { let (a, b) = views::mini::sizes(n); let s = if open { b } else { a }; let p = if clear && !n.on { 20.0 } else { 0.0 }; (s.0 + p, s.1 + p) }
#[cfg(target_os = "macos")]
fn ns_window(w: &Window) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::AppKit(h) = w.window_handle().ok()?.as_raw() else { return None };
    // The view belongs to a live winit window and this runs on the main thread.
    let v: &objc2_app_kit::NSView = unsafe { h.ns_view.cast().as_ref() };
    v.window()
}
/// Move and resize the capsule's window in one step, so no frame shows it half done. The picture already on screen
/// stays where it is instead of being stretched to the new size.
#[cfg(target_os = "macos")]
fn place_mini(w: &Window, from: (f64, f64), to: (f64, f64), size: (f32, f32), an: views::mini::Anchor) {
    use objc2::{msg_send, runtime::AnyObject};
    let sf = w.scale_factor();
    let Some(n) = ns_window(w) else { return };
    unsafe {
        if let Some(v) = n.contentView() {
            let g = objc2_foundation::NSString::from_str(if an.up { "bottom" } else { "top" });
            let l: *mut AnyObject = msg_send![&*v, layer];
            if !l.is_null() {
                let _: () = msg_send![l, setContentsGravity: &*g];
                let subs: *mut AnyObject = msg_send![l, sublayers];
                if !subs.is_null() { let c: usize = msg_send![subs, count]; for i in 0..c { let s: *mut AnyObject = msg_send![subs, objectAtIndex: i]; let _: () = msg_send![s, setContentsGravity: &*g]; } }
            }
        }
        let mut f = n.frame();
        let h = size.1 as f64 / sf;
        // This system counts upwards from the bottom of the screen.
        f.origin.x += (to.0 - from.0) / sf;
        f.origin.y += f.size.height - h - (to.1 - from.1) / sf;
        f.size.width = size.0 as f64 / sf; f.size.height = h;
        n.setFrame_display(f, false);
    }
}
#[cfg(not(target_os = "macos"))]
fn place_mini(w: &Window, _: (f64, f64), to: (f64, f64), size: (f32, f32), _: views::mini::Anchor) {
    #[cfg(windows)]
    {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER}};
        // The window has no frame, so its outside and inside are the same size.
        if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) { unsafe { let _ = SetWindowPos(HWND(h.hwnd.get() as *mut _), None, to.0.round() as i32, to.1.round() as i32, size.0.round() as i32, size.1.round() as i32, SWP_NOACTIVATE | SWP_NOZORDER); } }
    }
    #[cfg(not(windows))]
    { w.set_outer_position(PhysicalPosition::new(to.0, to.1)); let _ = w.request_inner_size(winit::dpi::PhysicalSize::new(size.0 as u32, size.1 as u32)); }
}
/// The camera housing at the top of the screen, if this one has it.
#[cfg(target_os = "macos")]
fn notch_of(w: &Window, k: f32) -> views::mini::Notch {
    let sf = w.scale_factor() as f32 / k;
    let mut n = views::mini::Notch { on: true, w: 0.0, h: 32.0 };
    if let Some(s) = ns_window(w).and_then(|w| w.screen()) { unsafe {
        let top = s.safeAreaInsets().top as f32;
        if top > 0.0 { let (f, l, r) = (s.frame(), s.auxiliaryTopLeftArea(), s.auxiliaryTopRightArea()); n.w = ((f.size.width - l.size.width - r.size.width) as f32).max(0.0) * sf; n.h = top * sf; }
    } }
    n
}
#[cfg(not(target_os = "macos"))]
fn notch_of(_: &Window, _: f32) -> views::mini::Notch { Default::default() }
/// Above the menu bar, on every space, including beside full-screen apps.
#[cfg(target_os = "macos")]
fn pin(w: &Window) {
    use objc2_app_kit::NSWindowCollectionBehavior as B;
    if let Some(w) = ns_window(w) { unsafe { w.setLevel(26); w.setCollectionBehavior(B::CanJoinAllSpaces | B::Stationary | B::FullScreenAuxiliary | B::IgnoresCycle); w.setMovable(false); } }
}
#[cfg(not(target_os = "macos"))]
fn pin(_: &Window) {}

fn eq_file(p: &std::path::Path, tx: &crossbeam_channel::Sender<Done>) {
    let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let text = std::fs::read(p).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
    let _ = tx.send(Done::EqFile(name, text));
}
fn reveal(p: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(p).spawn();
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", p.display())).spawn(); }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = p;
}
