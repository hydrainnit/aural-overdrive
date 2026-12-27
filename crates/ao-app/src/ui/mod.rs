//! Immediate-mode toolkit. Views are plain functions that draw and react in one pass; all motion is
//! springs keyed by id, so anything can be interrupted at any moment.
pub mod icons;
pub mod skin;
use crate::gfx::{text::{Shaped, Style, Text}, DrawList, Gfx, Inst, Pass, Rgba};
pub use crate::gfx::text::{style, Face};
pub use icons::Icon;
pub use skin::{a, mix, Skin};
use std::{collections::{HashMap, HashSet}, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect { x, y, w, h } }
impl Rect {
    pub fn r(&self) -> f32 { self.x + self.w }
    pub fn b(&self) -> f32 { self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w / 2.0 }
    pub fn cy(&self) -> f32 { self.y + self.h / 2.0 }
    pub fn has(&self, p: (f32, f32)) -> bool { p.0 >= self.x && p.0 < self.r() && p.1 >= self.y && p.1 < self.b() }
    pub fn pad(&self, l: f32, t: f32, r: f32, b: f32) -> Rect { rect(self.x + l, self.y + t, self.w - l - r, self.h - t - b) }
    pub fn scale(&self, k: f32) -> Rect { let (w, h) = (self.w * k, self.h * k); rect(self.cx() - w / 2.0, self.cy() - h / 2.0, w, h) }
    pub fn and(&self, o: Rect) -> Rect { let (x, y) = (self.x.max(o.x), self.y.max(o.y)); rect(x, y, (self.r().min(o.r()) - x).max(0.0), (self.b().min(o.b()) - y).max(0.0)) }
    pub fn touches(&self, o: Rect) -> bool { self.x < o.r() && o.x < self.r() && self.y < o.b() && o.y < self.b() }
}

pub type Id = u64;
pub fn id(s: &str, n: u64) -> Id { ao_library::hash(s) ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(17) }

#[derive(Clone, Copy, Debug)]
pub struct Spring { pub response: f32, pub damp: f32 }
pub const SNAP: Spring = Spring { response: 0.32, damp: 0.86 };
pub const SURGE: Spring = Spring { response: 0.45, damp: 0.62 };
pub const GLIDE: Spring = Spring { response: 0.52, damp: 1.0 };
pub const NAV: Spring = Spring { response: 0.38, damp: 0.86 };
pub const SLOW: Spring = Spring { response: 1.3, damp: 1.0 };
struct Anim { v: f32, vel: f32, seen: u64 }
impl Ctx { pub fn at(&self) -> f32 { self.time } }
/// Everything that belongs to one window. Two windows share the renderer and swap this.
#[derive(Default)]
pub struct Ctx { pub inp: Input, anims: HashMap<Id, Anim>, scrolls: HashMap<Id, Scroll>, blocks: Vec<(u8, Rect)>, blocks_next: Vec<(u8, Rect)>, active: Option<Id>, focus: Option<Id>, tick: u64, pub moving: bool, w: f32, h: f32, time: f32 }

#[derive(Clone, Debug, PartialEq)]
pub enum Key { Enter, Back }
#[derive(Default)]
pub struct Input {
    pub mouse: (f32, f32), pub down: bool, pub pressed: bool, pub released: bool, pub right: bool, pub double: bool,
    /// Trackpad movement in px (already smooth) and wheel notches (smoothed here).
    pub scroll: (f32, f32), pub notch: (f32, f32),
    pub keys: Vec<(Key, bool)>, pub text: String, pub shift: bool, pub press_at: (f32, f32),
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Resp { pub hover: bool, pub held: bool, pub clicked: bool, pub double: bool, pub right: bool }
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Cursor { #[default] Arrow, Hand, Text }
#[derive(Default, Clone, Copy)]
struct Scroll { pos: f32, to: f32, max: f32, seen: f32 }

pub struct Ui {
    pub g: Gfx, pub t: Text, pub dl: DrawList, pub inp: Input, pub skin: Skin,
    pub w: f32, pub h: f32, pub dt: f32, pub time: f32, tick: u64,
    anims: HashMap<Id, Anim>, scrolls: HashMap<Id, Scroll>,
    clip: Vec<(Rect, f32)>, pub fade: f32,
    /// Interaction level: 0 page, 1 full-screen player, 2 chrome, 3 menus.
    pub level: u8, blocks: Vec<(u8, Rect)>, blocks_next: Vec<(u8, Rect)>,
    active: Option<Id>, pub focus: Option<Id>, pub cursor: Cursor, pub moving: bool, pub still: bool,
    /// A widget claimed the press this frame, so it is not a window drag.
    pub claimed: bool,
    pub wants: HashSet<u64>,
    /// How panels are made (0 glass, 1 solid, 2 line), and how much of the bottom the player covers.
    pub surface: usize, pub foot: f32, /** colour of page titles */ pub head: Rgba,
    pub edit: Option<(Id, String)>, grab: Option<(Id, f64, f32)>, pub secret: bool, /** only while screenshots are being checked */ pub audit: Option<Audit>,
}

/// What was drawn where, so a test can find things that collide.
#[derive(Default)]
pub struct Audit { panels: Vec<(u32, Rect)>, items: Vec<(u32, Rect, String, bool)> }
impl Audit {
    fn found(&self, w: f32, h: f32) -> Vec<String> {
        let mut v = vec![];
        let r = |r: &Rect| format!("{:.0},{:.0} {:.0}x{:.0}", r.x, r.y, r.w, r.h);
        for (l, i, n, ctl) in &self.items {
            if i.x < -1.0 || i.y < -1.0 || i.r() > w + 1.0 || i.b() > h + 1.0 { v.push(format!("off the window: {n} [{}]", r(i))); }
            // The smallest panel that holds the middle of the item is the one it belongs to.
            let home = self.panels.iter().filter(|(pl, p)| pl == l && p.has((i.cx(), i.cy())) && p.w * p.h > i.w * i.h * 1.05).min_by(|a, b| (a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h)));
            if let Some((_, p)) = home {
                let gap = (i.x - p.x).min(p.r() - i.r()).min(i.y - p.y).min(p.b() - i.b());
                if gap < if p.h < 70.0 { 3.0 } else if *ctl { 11.0 } else { 9.0 } { v.push(format!("{gap:.0} px from the edge of its card: {n} [{}] in [{}]", r(i), r(p))); }
            }
        }
        for (k, a) in self.items.iter().enumerate() { for b in &self.items[k + 1..] {
            if a.0 != b.0 { continue; }
            let o = a.1.and(b.1);
            // Words belong inside their own button.
            if a.3 != b.3 { let (c, t) = if a.3 { (a, b) } else { (b, a) }; if c.1.pad(-3.0, -3.0, -3.0, -3.0).and(t.1) == t.1 || c.2 == "slider" { continue; } }
            if o.w > 3.0 && o.h > 3.0 { v.push(format!("overlap {:.0}x{:.0}: {} [{}] with {} [{}]", o.w, o.h, a.2, r(&a.1), b.2, r(&b.1))); }
        } }
        v
    }
}

impl Ui {
    pub fn audit_report(&mut self) -> Vec<String> { let (w, h) = (self.w, self.h); self.audit.replace(Audit::default()).map_or(vec![], |a| a.found(w, h)) }
    fn seen(&mut self, r: Rect, n: &str, ctl: bool) {
        if self.audit.is_none() || self.fade < 0.35 { return; }
        // Things partly scrolled out of view are not mistakes.
        let c = self.clip();
        if r.x < c.x - 0.5 && c.x > 0.0 || r.y < c.y || r.b() > c.b() || r.r() > c.r() + 0.5 && c.r() < self.w { return; }
        let l = self.dl.layer as u32 * 8 + self.level as u32;
        if let Some(a) = &mut self.audit { a.items.push((l, r, n.to_string(), ctl)); }
    }
    fn seen_panel(&mut self, r: Rect) { if self.fade > 0.35 && r.w > 150.0 && r.h > 50.0 { let l = self.dl.layer as u32 * 8 + self.level as u32; if let Some(a) = &mut self.audit { a.panels.push((l, r)); } } }
    pub fn new(g: Gfx) -> Self {
        Ui { g, t: Text::new(), dl: DrawList::default(), inp: Input::default(), skin: skin::load("nightshift"), w: 0.0, h: 0.0, dt: 0.016, time: 0.0, tick: 0, anims: HashMap::new(), scrolls: HashMap::new(), clip: vec![], fade: 1.0, level: 0,
            blocks: vec![], blocks_next: vec![], active: None, focus: None, cursor: Cursor::Arrow, moving: false, still: false, claimed: false, wants: HashSet::new(), surface: 0, foot: 130.0, head: [1.0; 4], edit: None, grab: None, secret: false, audit: None }
    }
    pub fn begin(&mut self, w: f32, h: f32, scale: f32, dt: f32) {
        self.w = w; self.h = h; self.dt = dt.clamp(0.0005, 0.05); self.time += self.dt; self.tick += 1;
        self.g.atlas_tidy();
        self.t.begin(scale, self.g.atlas_epoch);
        self.dl.clear();
        self.clip = vec![(rect(0.0, 0.0, w, h), 0.0)];
        self.fade = 1.0; self.level = 0; self.cursor = Cursor::Arrow; self.moving = false; self.claimed = false;
        self.blocks = std::mem::take(&mut self.blocks_next);
        if self.tick % 900 == 0 { let t = self.tick; self.anims.retain(|_, a| a.seen + 900 > t); }
    }
    pub fn swap(&mut self, c: &mut Ctx) {
        use std::mem::swap;
        swap(&mut self.inp, &mut c.inp); swap(&mut self.anims, &mut c.anims); swap(&mut self.scrolls, &mut c.scrolls); swap(&mut self.blocks, &mut c.blocks); swap(&mut self.blocks_next, &mut c.blocks_next); swap(&mut self.active, &mut c.active); swap(&mut self.focus, &mut c.focus); swap(&mut self.tick, &mut c.tick); swap(&mut self.moving, &mut c.moving); swap(&mut self.w, &mut c.w); swap(&mut self.h, &mut c.h); swap(&mut self.time, &mut c.time);
    }
    /// Panels follow the chosen style; round things stay round.
    fn round(&self, r: Rect, rad: f32) -> f32 { if self.surface == 1 && rad < r.w.min(r.h) * 0.49 { rad * 0.32 } else { rad } }
    pub fn end(&mut self) {
        if self.inp.pressed && !self.claimed { self.focus = None; }
        if !self.inp.down { self.active = None; }
        let i = &mut self.inp;
        i.pressed = false; i.released = false; i.right = false; i.double = false; i.scroll = (0.0, 0.0); i.notch = (0.0, 0.0); i.keys.clear(); i.text.clear();
    }

    // ---- motion
    pub fn anim(&mut self, k: Id, to: f32, s: Spring) -> f32 { self.anim_from(k, to, to, s) }
    /// Starts at `from` the first time this id is seen.
/// Where a spring is now, without moving it.
    pub fn anim_from(&mut self, k: Id, from: f32, to: f32, s: Spring) -> f32 {
        let tick = self.tick;
        let a = self.anims.entry(k).or_insert(Anim { v: from, vel: 0.0, seen: tick });
        // Not drawn last frame: a fresh appearance, so replay from the start.
        if a.seen + 2 < tick && from != to { a.v = from; a.vel = 0.0; }
        a.seen = tick;
        // One bad number must not stay for the rest of the session.
        if !a.v.is_finite() || !a.vel.is_finite() { a.v = if to.is_finite() { to } else { 0.0 }; a.vel = 0.0; }
        if self.still { a.v = to; a.vel = 0.0; return to; }
        let w = std::f32::consts::TAU / s.response;
        let n = (self.dt / 0.004).ceil().max(1.0);
        let h = self.dt / n;
        for _ in 0..n as u32 { a.vel += (w * w * (to - a.v) - 2.0 * s.damp * w * a.vel) * h; a.v += a.vel * h; }
        let eps = 0.0008 * (1.0 + to.abs() * 0.05);
        if (a.v - to).abs() < eps && a.vel.abs() < eps * 8.0 { a.v = to; a.vel = 0.0; } else { self.moving = true; }
        a.v
    }
    /// Where a spring is now, without moving it.
    pub fn anim_now(&self, k: Id) -> f32 { self.anims.get(&k).map_or(0.0, |a| a.v) }
    pub fn on(&mut self, k: Id, on: bool) -> f32 { self.anim(k, on as u8 as f32, SNAP).clamp(0.0, 1.2) }

    // ---- clipping and hit testing
    pub fn push_clip(&mut self, r: Rect, feather: f32) { let c = self.clip.last().unwrap().0.and(r); self.clip.push((c, feather)); }
    pub fn pop_clip(&mut self) { self.clip.pop(); }
    pub fn clip(&self) -> Rect { self.clip.last().unwrap().0 }
    pub fn visible(&self, r: Rect) -> bool { self.clip().touches(r) }
    /// Everything under `r` on lower levels stops reacting to the pointer.
    pub fn block(&mut self, r: Rect) { self.blocks_next.push((self.level, r)); }
    pub fn hot(&self, r: Rect) -> bool {
        let m = self.inp.mouse;
        r.has(m) && self.clip().has(m) && !self.blocks.iter().any(|(l, b)| *l > self.level && b.has(m))
    }
    pub fn touch(&mut self, k: Id, r: Rect) -> Resp {
        let hot = self.hot(r) && self.active.map_or(true, |x| x == k);
        if hot && (self.inp.pressed || self.inp.right) { self.claimed = true; if self.inp.pressed { self.active = Some(k); } }
        let held = self.active == Some(k) && (self.inp.down || self.inp.released);
        Resp { hover: hot, held, clicked: hot && held && self.inp.released, double: hot && self.inp.double, right: hot && self.inp.right }
    }
    pub fn button(&mut self, k: Id, r: Rect) -> Resp { let x = self.touch(k, r); if x.hover { self.cursor = Cursor::Hand; } x }

    // ---- drawing
    fn inst(&self, r: Rect) -> Inst {
        let (c, f) = *self.clip.last().unwrap();
        Inst { rect: [r.x, r.y, r.w, r.h], clip: [c.x, c.y, c.r(), c.b()], ex: [0.0, 0.0, f, 0.0], ..Default::default() }
    }
    fn put(&mut self, mut i: Inst) {
        i.c0[3] *= self.fade; i.c1[3] *= self.fade;
        if i.c0[3] <= 0.0005 && i.c1[3] <= 0.0005 && i.edge[2] <= 0.0 { return; }
        self.dl.push(Pass::Quads, i);
    }
    pub fn fill(&mut self, r: Rect, rad: f32, c: Rgba) { self.grad(r, rad, c, c); }
    pub fn grad(&mut self, r: Rect, rad: f32, top: Rgba, bottom: Rgba) { let mut i = self.inst(r); i.c0 = top; i.c1 = bottom; i.edge = [0.0, 0.0, 0.0, rad]; self.put(i); }
    /// Fill plus the brand's lit edge.
    pub fn card(&mut self, r: Rect, rad: f32, c: Rgba, boost: f32) {
        self.seen_panel(r);
        let rad = self.round(r, rad);
        let mut i = self.inst(r);
        let (s, f) = (self.skin, self.fade);
        i.c0 = c; i.c1 = c;
        i.edge = [(s.edge.0 * 0.7 + boost) * f, (s.edge.1 * 0.6 + boost * 0.5) * f, 1.0, rad];
        i.uv = [s.edge_rgb[0], s.edge_rgb[1], s.edge_rgb[2], 0.0];
        if s.light { let b = s.border; i.uv = [b[0], b[1], b[2], 0.0]; i.edge[0] = (0.08 + boost) * f; i.edge[1] = (0.10 + boost) * f; }
        if self.surface == 2 { i.c0[3] *= 0.45; i.c1[3] *= 0.45; i.uv = [s.ink[0], s.ink[1], s.ink[2], 0.0]; i.edge[0] = (0.20 + boost) * f; i.edge[1] = i.edge[0]; }
        self.put(i);
    }
    pub fn outline(&mut self, r: Rect, rad: f32, c: Rgba, w: f32) { let mut i = self.inst(r); let f = self.fade; i.edge = [c[3] * f, c[3] * f, w, rad]; i.uv = [c[0], c[1], c[2], 0.0]; self.put(i); }
    pub fn shadow(&mut self, r: Rect, rad: f32, soft: f32, dy: f32, alpha: f32) {
        let mut i = self.inst(rect(r.x, r.y + dy, r.w, r.h));
        i.c0 = [0.0, 0.0, 0.0, if self.skin.light { alpha * 0.35 } else { alpha }]; i.edge = [0.0, 0.0, 0.0, rad]; i.k = [1.0, soft, 0.0, 0.0];
        self.put(i);
    }
    pub fn glow(&mut self, r: Rect, rad: f32, soft: f32, c: Rgba) { let mut i = self.inst(r); i.c0 = c; i.edge = [0.0, 0.0, 0.0, rad]; i.k = [1.0, soft, 0.0, 0.0]; i.ex[3] = 0.75; self.put(i); }
    /// Frosted panel over the content layer. Only valid on layers above 0.
    pub fn glass(&mut self, r: Rect, rad: f32, tint: f32, boost: f32) {
        self.seen_panel(r);
        let rad = self.round(r, rad);
        if self.surface > 0 {
            let s = self.skin;
            if self.surface == 1 { self.shadow(r, rad, 18.0, 6.0, 0.35); let mut c = s.raised; c[3] = 1.0; self.fill(r, rad, c); self.outline(r, rad, a(s.ink, 0.10 + boost), 1.0); }
            else { let mut c = s.bg; c[3] = 0.94; self.fill(r, rad, c); self.outline(r, rad, a(s.ink, 0.46 + boost), 1.3); }
            return;
        }
        self.shadow(r, rad, 30.0, 12.0, 0.45);
        let (s, f) = (self.skin, self.fade);
        let mut i = self.inst(r);
        i.c0 = [s.glass[0], s.glass[1], s.glass[2], tint / f.max(0.01)];
        i.k = [6.0, 0.0, 0.0, f]; i.edge = [s.edge.0 + boost, s.edge.1 + boost * 0.5, 1.0, rad]; i.uv = [s.edge_rgb[0], s.edge_rgb[1], s.edge_rgb[2], 0.0];
        self.put(i);
    }
    /// Straight segment with round ends; `halo` 0..1 adds glow.
    pub fn line(&mut self, p: (f32, f32), q: (f32, f32), w: f32, c0: Rgba, c1: Rgba, halo: f32, add: f32) {
        let m = w * 0.5 + if halo > 0.0 { w * 5.0 } else { 1.0 };
        let r = rect(p.0.min(q.0) - m, p.1.min(q.1) - m, (p.0 - q.0).abs() + 2.0 * m, (p.1 - q.1).abs() + 2.0 * m);
        let mut i = self.inst(r);
        i.uv = [p.0 - r.x, p.1 - r.y, q.0 - r.x, q.1 - r.y]; i.c0 = c0; i.c1 = c1; i.k = [8.0, w, 0.0, halo]; i.ex[3] = add;
        self.put(i);
    }
    /// Arc in turns, clockwise from 12 o'clock.
    pub fn arc(&mut self, c: (f32, f32), rad: f32, start: f32, sweep: f32, w: f32, col: Rgba) {
        let mut i = self.inst(rect(c.0 - rad, c.1 - rad, rad * 2.0, rad * 2.0)); i.uv = [start, sweep, w, 0.0]; i.c0 = col; i.k = [9.0, 0.0, 0.0, 0.0]; self.put(i);
    }
    pub fn vis(&mut self, mode: u32, r: Rect, alpha: f32) { let mut i = self.inst(r); i.c0 = [1.0, 1.0, 1.0, alpha * self.fade]; i.k = [mode as f32, 0.0, 0.0, 0.0]; self.dl.push(Pass::Vis, i); }
    pub fn hero(&mut self, r: Rect, rad: f32, tilt: (f32, f32), m: f32, alpha: f32) {
        let mut i = self.inst(r); i.c0 = [1.0, 1.0, 1.0, alpha]; i.k = [5.0, 0.0, 0.0, m]; i.uv = [0.0, 0.0, 1.0, 1.0]; i.edge = [0.24, 0.05, 1.0, rad]; i.ex[0] = tilt.0; i.ex[1] = tilt.1; self.put(i);
    }
    /// Artwork by cache key. Missing covers are requested and fade in.
    pub fn art(&mut self, key: u64, r: Rect, rad: f32, alpha: f32) {
        if !self.visible(r) { return; }
        match self.g.thumb(key) {
            Some(l) => {
                let f = self.anim_from(id("art", key), 0.0, 1.0, GLIDE).clamp(0.0, 1.0);
                if f < 0.99 { let c = a(self.skin.ink, 0.06 * alpha); self.fill(r, rad, c); }
                let mut i = self.inst(r); i.c0 = [1.0, 1.0, 1.0, alpha * f]; i.k = [4.0, 0.0, l as f32, 0.0]; i.uv = [0.0, 0.0, 1.0, 1.0]; i.edge = [0.16, 0.03, 1.0, rad]; self.put(i);
            }
            None => { self.wants.insert(key); let c = a(self.skin.ink, 0.06 * alpha); self.fill(r, rad, c); }
        }
    }
    pub fn icon(&mut self, i: Icon, cx: f32, cy: f32, size: f32, c: Rgba) {
        let (svg, color) = icons::svg(i);
        let cell = self.t.svg(&mut self.g, i as usize, &svg, size, color);
        let k = self.t.scale;
        let mut n = self.inst(rect(((cx - cell.size[0] / 2.0) * k).round() / k, ((cy - cell.size[1] / 2.0) * k).round() / k, cell.size[0], cell.size[1]));
        n.uv = cell.uv; n.c0 = c; n.k[0] = if color { 3.0 } else { 2.0 };
        self.put(n);
    }
    /// Draw a shaped run with its top-left at (x, y). `scale` grows it around the left edge.
    pub fn run(&mut self, s: &Rc<Shaped>, x: f32, y: f32, c: Rgba, scale: f32) { self.run_with(s, x, y, scale, scale == 1.0, |_, _| Some((c, None))); }
    /// Per-glyph styling: `f(glyph index, glyph x)` gives a colour and an optional fill edge (second colour, edge x, softness).
    pub fn run_with(&mut self, s: &Rc<Shaped>, x: f32, y: f32, scale: f32, snap: bool, mut f: impl FnMut(usize, f32) -> Option<(Rgba, Option<(Rgba, f32, f32)>)>) { self.run_lift(s, x, y, scale, snap, |n, gx| f(n, gx).map(|(c, e)| (c, e, 0.0))) }
    /// As `run_with`, with a vertical shift for each letter.
    pub fn run_lift(&mut self, s: &Rc<Shaped>, x: f32, y: f32, scale: f32, snap: bool, mut f: impl FnMut(usize, f32) -> Option<(Rgba, Option<(Rgba, f32, f32)>, f32)>) {
        let k = self.t.scale;
        let (x, y) = if snap { ((x * k).round() / k, (y * k).round() / k) } else { (x, y) };
        if !self.visible(rect(x - 40.0, y - 40.0, s.w * scale + 80.0, s.h * scale + 80.0)) { return; }
        let mut ink = (f32::MAX, f32::MAX, 0f32, 0f32);
        let mut faint = true;
        for (n, gl) in s.glyphs.iter().enumerate() {
            let Some(cell) = self.t.cell(&mut self.g, gl.key) else { continue };
            let Some((c, fill, dy)) = f(n, gl.x) else { continue };
            let mut i = self.inst(rect(x + (gl.x + cell.off[0]) * scale, y + (gl.y + cell.off[1]) * scale + dy, cell.size[0] * scale, cell.size[1] * scale));
            if self.audit.is_some() { let q = i.rect; ink = (ink.0.min(q[0] + 1.0), ink.1.min(q[1] + 1.0), ink.2.max(q[0] + q[2] - 1.0), ink.3.max(q[1] + q[3] - 1.0)); faint &= c[3] < 0.3; }
            i.uv = cell.uv; i.c0 = c; i.k[0] = if cell.color { 3.0 } else { 2.0 };
            if let (Some((c1, edge, soft)), false) = (fill, cell.color) { i.c1 = c; i.c0 = c1; i.ex[0] = edge; i.ex[1] = soft; i.k[0] = 10.0; }
            self.put(i);
        }
        if self.audit.is_some() && ink.2 > 0.0 && !faint { let n = format!("“{}”", self.t.said(s)); self.seen(rect(ink.0, ink.1, ink.2 - ink.0, ink.3 - ink.1), &n, false); }
    }
    /// Text bent around a circle, centred on `at` radians clockwise from the top. Joined letters turn together.
    pub fn arc_text(&mut self, s: &Rc<Shaped>, cx: f32, cy: f32, rad: f32, at: f32, mut f: impl FnMut(usize) -> (Rgba, f32)) {
        let start = at - s.w / rad * 0.5;
        for (n, gl) in s.glyphs.iter().enumerate() {
            let Some(cell) = self.t.cell(&mut self.g, gl.key) else { continue };
            let (c, lift) = f(n);
            let mid = gl.gx + gl.gw * 0.5;
            let an = start + mid / rad;
            let (lx, ly) = (gl.x + cell.off[0] + cell.size[0] * 0.5 - mid, cell.off[1] + cell.size[1] * 0.5 - rad - lift);
            let (px, py) = (cx + lx * an.cos() - ly * an.sin(), cy + lx * an.sin() + ly * an.cos());
            let mut i = self.inst(rect(px - cell.size[0] * 0.5, py - cell.size[1] * 0.5, cell.size[0], cell.size[1]));
            i.uv = cell.uv; i.c0 = c; i.k[0] = if cell.color { 3.0 } else { 2.0 }; i.ex[0] = if an == 0.0 { 1e-6 } else { an };
            self.put(i);
        }
    }
    /// Each letter moved and grown on its own: `f` gives colour, vertical shift and scale. Letters that belong
    /// together (marks on their base, joined-up words) share one move, so no script falls apart.
    pub fn run_free(&mut self, s: &Rc<Shaped>, x: f32, y: f32, mut f: impl FnMut(usize, f32) -> (Rgba, f32, f32)) {
        for (n, gl) in s.glyphs.iter().enumerate() {
            let Some(cell) = self.t.cell(&mut self.g, gl.key) else { continue };
            let c0 = gl.gx + gl.gw * 0.5;
            let (c, dy, k) = f(n, c0);
            let mut i = self.inst(rect(x + c0 + (gl.x + cell.off[0] - c0) * k, y + gl.y + dy + cell.off[1] * k, cell.size[0] * k, cell.size[1] * k));
            i.uv = cell.uv; i.c0 = c; i.k[0] = if cell.color { 3.0 } else { 2.0 };
            self.put(i);
        }
    }
    /// The run as soft light behind itself, the whole of it scaled by `sc`. `f` gives colour (alpha is strength), vertical shift and scale, as in `run_free`.
    pub fn halo(&mut self, s: &Rc<Shaped>, x: f32, y: f32, sc: f32, soft: f32, add: f32, mut f: impl FnMut(usize, f32) -> (Rgba, f32, f32)) {
        for (n, gl) in s.glyphs.iter().enumerate() {
            let c0 = gl.gx + gl.gw * 0.5;
            let (c, dy, k) = f(n, c0);
            let k = k * sc;
            if c[3] < 0.004 { continue; }
            let Some(cell) = self.t.halo(&mut self.g, gl.key, soft) else { continue };
            let mut i = self.inst(rect(x + c0 * sc + (gl.x + cell.off[0] - c0) * k, y + gl.y * sc + dy + cell.off[1] * k, cell.size[0] * k, cell.size[1] * k));
            i.uv = cell.uv; i.c0 = c; i.k[0] = 2.0; i.ex[3] = add;
            self.put(i);
        }
    }
    pub fn text(&mut self, x: f32, y: f32, s: &str, st: Style, c: Rgba) -> f32 { let r = self.t.shape(s, st, None); self.run(&r, x, y, c, 1.0); r.w }
    pub fn text_in(&mut self, x: f32, y: f32, max: f32, s: &str, st: Style, c: Rgba) -> f32 { if max <= 4.0 { return 0.0; } let r = self.t.fit(s, st, max); self.run(&r, x, y, c, 1.0); r.w }
    pub fn text_r(&mut self, xr: f32, y: f32, s: &str, st: Style, c: Rgba) -> f32 { let r = self.t.shape(s, st, None); self.run(&r, xr - r.w, y, c, 1.0); r.w }
    pub fn text_c(&mut self, cx: f32, y: f32, s: &str, st: Style, c: Rgba) -> f32 { let r = self.t.shape(s, st, None); self.run(&r, cx - r.w / 2.0, y, c, 1.0); r.w }

    // ---- scrolling
    /// Vertical scroll area. Returns the offset to subtract from y.
    pub fn scroll(&mut self, k: Id, r: Rect, content: f32) -> f32 {
        let max = (content - r.h).max(0.0);
        let hot = self.hot(r);
        let (d, n, dt, time) = (self.inp.scroll.1, self.inp.notch.1, self.dt, self.time);
        let s = self.scrolls.entry(k).or_default();
        s.max = max;
        if hot && (d != 0.0 || n != 0.0) { s.pos -= d; s.to = (if n != 0.0 { s.to } else { s.pos }) - n * 96.0; s.seen = time; }
        s.to = s.to.clamp(0.0, max);
        if d != 0.0 && hot { s.pos = s.pos.clamp(0.0, max); }
        let e = s.to - s.pos;
        s.pos += e * (1.0 - (-dt * 16.0).exp());
        if e.abs() < 0.3 { s.pos = s.to; } else { self.moving = true; }
        let (pos, seen) = (s.pos, s.seen);
        if max > 1.0 {
            let show = self.anim(id("bar", k), (time - seen < 1.0) as u8 as f32, SNAP);
            if time - seen < 1.0 { self.moving = true; }
            let (h, c) = ((r.h * r.h / content).max(32.0), self.skin.ink);
            self.fill(rect(r.r() - 6.0, r.y + (r.h - h) * pos / max, 3.0, h), 1.5, a(c, 0.35 * show));
        }
        pos
    }
    pub fn scroll_x(&mut self, k: Id, r: Rect, content: f32) -> f32 {
        let max = (content - r.w).max(0.0);
        let hot = self.hot(r);
        let (dx, nx, dt, shift, ny) = (self.inp.scroll.0, self.inp.notch.0, self.dt, self.inp.shift, self.inp.notch.1);
        let n = nx + if shift { ny } else { 0.0 };
        let s = self.scrolls.entry(k).or_default();
        if hot && (dx != 0.0 || n != 0.0) { s.pos -= dx; s.to = (if n != 0.0 { s.to } else { s.pos }) - n * 180.0; }
        s.to = s.to.clamp(0.0, max); s.max = max;
        if dx != 0.0 && hot { s.pos = s.pos.clamp(0.0, max); }
        let e = s.to - s.pos;
        s.pos += e * (1.0 - (-dt * 12.0).exp());
        if e.abs() < 0.3 { s.pos = s.to; } else { self.moving = true; }
        s.pos
    }
    pub fn scroll_to(&mut self, k: Id, y: f32) { let s = self.scrolls.entry(k).or_default(); s.to = y; if self.still { s.pos = y; } }
    pub fn scroll_end(&self, k: Id) -> f32 { self.scrolls.get(&k).map(|s| s.max).unwrap_or(0.0) }

    // ---- widgets
    pub fn icon_button(&mut self, k: Id, i: Icon, cx: f32, cy: f32, size: f32, on: bool) -> bool {
        let r = rect(cx - size * 0.95, cy - size * 0.95, size * 1.9, size * 1.9);
        self.seen(r.scale(0.7), &format!("icon {}", i as usize), true);
        let x = self.button(k, r);
        let h = self.on(k ^ 1, x.hover);
        let p = self.anim(k ^ 2, if x.held { 0.86 } else { 1.0 }, SURGE);
        let s = self.skin;
        self.fill(r.scale(p), r.w / 2.0, a(s.ink, 0.09 * h));
        let c = if on { s.accent } else { mix(s.ink2, s.ink, h) };
        self.icon(i, cx, cy, size, c);
        if on { self.fill(rect(cx - 2.0, cy + size * 0.74, 4.0, 4.0), 2.0, s.accent); }
        x.clicked
    }
    /// Pill button. `solid` is the one primary action.
    pub fn pill(&mut self, k: Id, x: f32, y: f32, icon: Option<Icon>, label: &str, solid: bool) -> (bool, f32) {
        let st = style(Face::Semi, 13.0);
        let (tw, h) = (self.t.width(label, st), 38.0);
        let w = tw + 36.0 + if icon.is_some() { 22.0 } else { 0.0 };
        let r = rect(x, y, w, h);
        self.seen(r, &format!("button {label}"), true);
        let q = self.button(k, r);
        let (hv, p) = (self.on(k ^ 1, q.hover), self.anim(k ^ 2, if q.held { 0.965 } else { 1.0 }, SURGE));
        let s = self.skin;
        let b = r.scale(p);
        let fg = if solid { self.fill(b, h / 2.0, mix(s.accent, s.ink, hv * 0.25)); s.on_accent } else { self.card(b, h / 2.0, a(s.ink, 0.06 + 0.06 * hv), 0.08 * hv); s.ink };
        let mut tx = x + 18.0;
        if let Some(i) = icon { self.icon(i, x + 25.0, r.cy(), 16.0, fg); tx += 22.0; }
        self.text(tx, y + 10.2, label, st, fg);
        (q.clicked, w)
    }
    pub fn chip(&mut self, k: Id, x: f32, y: f32, label: &str, on: bool) -> (bool, f32) {
        let st = style(Face::Medium, 12.0);
        let w = self.t.width(label, st) + 24.0;
        let r = rect(x, y, w, 28.0);
        self.seen(r, &format!("chip {label}"), true);
        let q = self.button(k, r);
        let (h, o) = (self.on(k ^ 1, q.hover), self.on(k ^ 2, on).min(1.0));
        let s = self.skin;
        self.card(r, 14.0, mix(a(s.ink, 0.04 + 0.05 * h), s.accent, o), 0.05 * h);
        self.text(x + 12.0, y + 6.0, label, st, mix(mix(s.ink2, s.ink, h), s.on_accent, o));
        (q.clicked, w)
    }
    /// Segmented control with a sliding thumb.
    pub fn segments(&mut self, k: Id, x: f32, y: f32, labels: &[&str], sel: usize) -> (Option<usize>, f32) {
        let st = style(Face::Medium, 12.5);
        let ws: Vec<f32> = labels.iter().map(|l| self.t.width(l, st) + 28.0).collect();
        let total: f32 = ws.iter().sum::<f32>() + 6.0;
        let s = self.skin;
        self.seen(rect(x, y, total, 34.0), &format!("tabs {}", labels[0]), true);
        self.card(rect(x, y, total, 34.0), 17.0, a(s.ink, 0.05), 0.0);
        let sx: f32 = ws[..sel].iter().sum();
        let (tx, tw) = (self.anim(k ^ 1, sx, NAV), self.anim(k ^ 2, ws[sel], NAV));
        self.fill(rect(x + 3.0 + tx, y + 3.0, tw, 28.0), 14.0, s.accent);
        let (mut cx, mut hit) = (x + 3.0, None);
        for (i, l) in labels.iter().enumerate() {
            let q = self.button(id("seg", k ^ i as u64), rect(cx, y, ws[i], 34.0));
            let at = ws[..i].iter().sum::<f32>();
            // How much of this label the moving pill covers.
            let o = (((tx + tw).min(at + ws[i]) - tx.max(at)) / ws[i]).clamp(0.0, 1.0);
            let h = self.on(id("segh", k ^ i as u64), q.hover);
            self.text(cx + 14.0, y + 8.6, l, st, mix(mix(s.ink2, s.ink, h), s.on_accent, o));
            if q.clicked { hit = Some(i); }
            cx += ws[i];
        }
        (hit, total)
    }
    pub fn toggle(&mut self, k: Id, x: f32, y: f32, on: bool) -> bool {
        let r = rect(x, y, 42.0, 24.0);
        self.seen(r, "switch", true);
        let q = self.button(k, r);
        let t = self.anim(k ^ 1, on as u8 as f32, NAV);
        let s = self.skin;
        self.card(r, 12.0, mix(a(s.ink, 0.10), s.accent, t.clamp(0.0, 1.0)), if q.hover { 0.08 } else { 0.0 });
        self.fill(rect(x + 3.0 + 18.0 * t, y + 3.0, 18.0, 18.0), 9.0, mix(s.ink, s.on_accent, t.clamp(0.0, 1.0)));
        q.clicked
    }
    /// Horizontal slider, 0..1. Returns a new value while dragged.
    pub fn slider(&mut self, k: Id, r: Rect, v: f32) -> Option<f32> {
        let q = self.button(k, rect(r.x - 6.0, r.cy() - 11.0, r.w + 12.0, 22.0));
        self.seen(r, "slider", true);
        let h = self.on(k ^ 1, q.hover || q.held);
        let s = self.skin;
        let th = 3.0 + 2.0 * h;
        let v = v.clamp(0.0, 1.0);
        self.fill(rect(r.x, r.cy() - th / 2.0, r.w, th), th / 2.0, a(s.ink, 0.16));
        self.fill(rect(r.x, r.cy() - th / 2.0, r.w * v, th), th / 2.0, s.accent);
        let d = 12.0 * h;
        self.fill(rect(r.x + r.w * v - d / 2.0, r.cy() - d / 2.0, d, d), d / 2.0, s.ink);
        q.held.then(|| ((self.inp.mouse.0 - r.x) / r.w).clamp(0.0, 1.0))
    }
    /// A number to drag sideways, scroll over, or click and type.
    pub fn num(&mut self, k: Id, r: Rect, v: f64, shown: &str, step: f64, log: bool) -> Option<f64> {
        let s = self.skin;
        if self.edit.as_ref().is_some_and(|e| e.0 == k) {
            let mut t = self.edit.take().unwrap().1;
            let enter = self.inp.keys.iter().any(|x| x.0 == Key::Enter);
            if enter { self.focus = None; }
            if self.focus != Some(k) {
                let l = t.trim().to_lowercase().replace(',', ".");
                let (l, m) = match l.strip_suffix('k') { Some(x) => (x.to_string(), 1000.0), None => (l, 1.0) };
                return l.trim().parse::<f64>().ok().map(|x| x * m);
            }
            self.field(k, r, &mut t, "", None);
            self.edit = Some((k, t));
            return None;
        }
        self.seen(r, "number", true);
        let q = self.button(k, r);
        let h = self.on(k ^ 1, q.hover || q.held);
        self.card(r, r.h / 2.0, a(s.ink, 0.04 + 0.05 * h), 0.05 * h);
        self.text_c(r.cx(), r.cy() - 7.6, shown, style(Face::Mono, 11.5), mix(s.ink2, s.ink, h));
        if q.hover && self.inp.pressed { self.grab = Some((k, v, self.inp.mouse.0)); }
        if let Some((_, v0, x0)) = self.grab.filter(|g| g.0 == k) {
            let d = (self.inp.mouse.0 - x0) as f64;
            if q.clicked && d.abs() < 3.0 { self.grab = None; self.focus = Some(k); self.claimed = true; self.edit = Some((k, String::new())); return None; }
            if self.inp.released { self.grab = None; }
            if d.abs() >= 3.0 { return Some(if log { v0 * 2f64.powf(d / 90.0) } else { v0 + d * step }); }
        }
        let n = self.inp.notch.1 as f64 + self.inp.scroll.1 as f64 * 0.05;
        if q.hover && self.inp.shift && n != 0.0 { return Some(if log { v * 2f64.powf(n / 12.0) } else { v + n * step * 4.0 }); }
        None
    }
    /// Single-line text field. Returns true when the text changed.
    pub fn field(&mut self, k: Id, r: Rect, value: &mut String, hint: &str, icon: Option<Icon>) -> bool {
        self.seen(r, &format!("field {hint}"), true);
        let q = self.touch(k, r);
        if q.hover { self.cursor = Cursor::Text; }
        if q.hover && self.inp.pressed { self.focus = Some(k); }
        let on = self.focus == Some(k);
        let f = self.on(k ^ 1, on);
        let s = self.skin;
        self.card(r, r.h / 2.0, a(s.ink, 0.05 + 0.03 * f), 0.10 * f);
        let mut x = r.x + 18.0;
        if let Some(i) = icon { self.icon(i, x + 8.0, r.cy(), 18.0, mix(s.ink3, s.ink, f)); x += 30.0; }
        let st = style(Face::Text, 15.0);
        let y = r.cy() - 10.2;
        let secret = std::mem::take(&mut self.secret);
        let mut changed = false;
        if on {
            let t = std::mem::take(&mut self.inp.text);
            if !t.is_empty() { value.push_str(&t); changed = true; }
            if self.inp.keys.iter().any(|(k, _)| *k == Key::Back) { changed |= value.pop().is_some(); }
        }
        let w = if value.is_empty() { self.text_in(x, y, r.r() - x - 14.0, hint, st, s.ink3); 0.0 } else { self.push_clip(rect(x, r.y, r.r() - x - 14.0, r.h), 0.0); let show = if secret { "•".repeat(value.chars().count()) } else { value.clone() }; let run = self.t.shape(&show, st, None); let room = r.r() - x - 16.0; let off = if on { (run.w - room).max(0.0) } else { 0.0 }; self.run(&run, x - off, y, s.ink, 1.0); self.pop_clip(); run.w - off };
        if on { self.moving = true; let b = (self.time * 1.9).fract() < 0.55; if b { self.fill(rect(x + w + 1.5, r.cy() - 9.0, 1.5, 18.0), 0.7, s.accent); } }
        changed
    }
}
