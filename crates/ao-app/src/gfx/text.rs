//! Text shaping and glyph caching. Shaped at physical size, cached by content, drawn as atlas quads.
pub mod scripts;
use super::Gfx;
use cosmic_text::{fontdb, Weight, Stretch, Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Wrap};
use std::{collections::HashMap, rc::Rc, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face { Condensed, Expanded, Title, Stage, Text, Medium, Semi, Mono }
impl Face {
    fn family(self) -> &'static str { match self { Face::Condensed => "AO Condensed", Face::Expanded => "AO Expanded", Face::Title => "AO Title", Face::Stage => "AO Stage", Face::Text => "AO Text", Face::Medium => "AO Text Medium", Face::Semi => "AO Text Semi", Face::Mono => "AO Mono" } }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style { pub face: Face, pub size: f32, pub track: f32, pub lead: f32 }
pub const fn style(face: Face, size: f32) -> Style { Style { face, size, track: 0.0, lead: 1.35 } }
impl Style {
    pub const fn track(mut self, t: f32) -> Self { self.track = t; self }
    pub const fn lead(mut self, l: f32) -> Self { self.lead = l; self }
}

#[derive(Clone, Copy)]
pub struct Glyph { pub key: CacheKey, /** logical px from the run origin; y from the first line's top */ pub x: f32, pub y: f32, pub w: f32, /** byte offset in the text */ pub at: u32,
    /** left edge and width of the letters that must move as one: a syllable with its marks, or a joined-up word */ pub gx: f32, pub gw: f32, /** which wrapped line */ pub row: u16 }
pub struct Shaped { pub glyphs: Vec<Glyph>, pub w: f32, pub h: f32, pub lines: usize, /** reads right to left */ pub rtl: bool }
#[derive(Clone, Copy)]
pub struct Cell { pub uv: [f32; 4], pub off: [f32; 2], pub size: [f32; 2], pub color: bool }

type Key = (String, Face, u32, i32, u32, u32);
pub struct Text { looks: HashMap<&'static str, (Weight, Stretch)>, fs: FontSystem, sc: SwashCache, shaped: HashMap<Key, (Rc<Shaped>, u64)>, cells: HashMap<CacheKey, Option<Cell>>, halos: HashMap<(CacheKey, u32), Option<Cell>>, icons: HashMap<(usize, u32), Cell>, epoch: u32, tick: u64, pub scale: f32 }

impl Text {
    pub fn new() -> Self {
        let mut db = fontdb::Database::new();
        for f in [include_bytes!("../../../../assets/fonts/AOCondensed.ttf") as &[u8], include_bytes!("../../../../assets/fonts/AOExpanded.ttf"), include_bytes!("../../../../assets/fonts/AOTitle.ttf"), include_bytes!("../../../../assets/fonts/AOStage.ttf"),
            include_bytes!("../../../../assets/fonts/AOText.ttf"), include_bytes!("../../../../assets/fonts/AOTextMedium.ttf"), include_bytes!("../../../../assets/fonts/AOTextSemi.ttf"), include_bytes!("../../../../assets/fonts/AOMono.ttf")] {
            db.load_font_source(fontdb::Source::Binary(Arc::new(f)));
        }
        // System fonts cover scripts the brand faces do not.
        db.load_system_fonts();
        // A fallback font is only considered when its width and weight equal what was asked for. The brand faces are
        // drawn condensed, expanded and heavy, so they are filed as plain ones here, or nothing could stand in for them.
        let looks = [Face::Condensed, Face::Expanded, Face::Title, Face::Stage, Face::Text, Face::Medium, Face::Semi, Face::Mono].iter().map(|f| {
            let n = f.family();
            let mut i = db.faces().find(|i| i.families.iter().any(|x| x.0 == n)).unwrap_or_else(|| panic!("font {n}")).clone();
            db.remove_face(i.id);
            i.weight = if matches!(f, Face::Text | Face::Medium | Face::Mono) { Weight::NORMAL } else { Weight::BOLD };
            i.stretch = Stretch::Normal;
            let w = i.weight;
            db.push_face_info(i);
            (n, (w, Stretch::Normal))
        }).collect();
        scripts::file(&mut db);
        db.set_sans_serif_family("AO Text");
        db.set_monospace_family("AO Mono");
        Text { looks, fs: FontSystem::new_with_locale_and_db_and_fallback("en-US".into(), db, scripts::Scripts), sc: SwashCache::new(), shaped: HashMap::new(), cells: HashMap::new(), halos: HashMap::new(), icons: HashMap::new(), epoch: 0, tick: 0, scale: 2.0 }
    }
    /// Call once per frame: drops entries that went unused for a while.
    pub fn begin(&mut self, scale: f32, epoch: u32) {
        self.tick += 1;
        if scale != self.scale { self.scale = scale; self.shaped.clear(); }
        if epoch != self.epoch { self.epoch = epoch; self.cells.clear(); self.halos.clear(); self.icons.clear(); }
        if self.tick % 600 == 0 { let t = self.tick; self.shaped.retain(|_, v| v.1 + 600 > t); }
    }
    pub fn shape(&mut self, s: &str, st: Style, wrap: Option<f32>) -> Rc<Shaped> {
        let key = (s.to_string(), st.face, (st.size * 64.0) as u32, (st.track * 1000.0) as i32, wrap.map(|w| (w * 4.0) as u32).unwrap_or(0), (st.lead * 100.0) as u32);
        if let Some(e) = self.shaped.get_mut(&key) { e.1 = self.tick; return e.0.clone(); }
        let k = self.scale;
        let mut b = Buffer::new_empty(Metrics::new(st.size * k, st.size * st.lead * k));
        b.set_wrap(&mut self.fs, if wrap.is_some() { Wrap::WordOrGlyph } else { Wrap::None });
        b.set_size(&mut self.fs, wrap.map(|w| w * k), None);
        let look = self.looks[st.face.family()];
        // Spacing letters apart would break scripts that join them.
        let at = Attrs::new().family(Family::Name(st.face.family())).weight(look.0).stretch(look.1).letter_spacing(if s.chars().any(scripts::joins) { 0.0 } else { st.track });
        if s.chars().any(|c| ('\u{3040}'..'\u{3100}').contains(&c)) {
            // Kana in the line: its characters are Japanese, and are drawn the Japanese way throughout.
            let mut parts: Vec<(&str, Attrs)> = vec![];
            let (mut from, mut was) = (0, None);
            for (i, c) in s.char_indices() { let j = scripts::wide(c); if was.is_some_and(|w| w != j) { parts.push((&s[from..i], if was == Some(true) { at.clone().family(Family::Name(scripts::JAPANESE)) } else { at.clone() })); from = i; } was = Some(j); }
            parts.push((&s[from..], if was == Some(true) { at.clone().family(Family::Name(scripts::JAPANESE)) } else { at.clone() }));
            b.set_rich_text(&mut self.fs, parts, &at, Shaping::Advanced, None);
        } else { b.set_text(&mut self.fs, s, &at, Shaping::Advanced); }
        b.shape_until_scroll(&mut self.fs, false);
        let (mut glyphs, mut w, mut lines, mut rtl): (Vec<Glyph>, f32, usize, bool) = (Vec::new(), 0.0, 0, false);
        let mut base = 0usize;
        let mut para = 0;
        for r in b.layout_runs() {
            // Offsets are given per paragraph; make them offsets into the whole text.
            while para < r.line_i { base += b.lines[para].text().len() + 1; para += 1; }
            w = w.max(r.line_w);
            rtl |= r.rtl;
            // Lines are placed by the views, so every one starts at zero, whichever way it reads.
            let x0 = r.glyphs.iter().map(|g| g.x).fold(f32::MAX, f32::min).max(0.0);
            let x0 = if r.rtl { x0 } else { 0.0 };
            let first = glyphs.len();
            for g in r.glyphs {
                let p = g.physical((-x0, r.line_y), 1.0);
                glyphs.push(Glyph { key: p.cache_key, x: p.x as f32 / k, y: p.y as f32 / k, w: g.w / k, at: (base + g.start) as u32, gx: (g.x - x0) / k, gw: g.w / k, row: lines as u16 });
            }
            let mut i = first;
            while i < glyphs.len() {
                let key = scripts::unit(s, glyphs[i].at as usize);
                let (mut j, mut a, mut z) = (i, f32::MAX, 0f32);
                while j < glyphs.len() && scripts::unit(s, glyphs[j].at as usize) == key { a = a.min(glyphs[j].gx); z = z.max(glyphs[j].gx + glyphs[j].gw); j += 1; }
                for g in &mut glyphs[i..j] { g.gx = a; g.gw = z - a; }
                i = j;
            }
            lines += 1;
        }
        let out = Rc::new(Shaped { glyphs, w: w / k, h: lines as f32 * st.size * st.lead, lines, rtl });
        self.shaped.insert(key, (out.clone(), self.tick));
        out
    }
    /// The words behind a shaped run, for messages about it.
    pub fn said(&self, r: &Rc<Shaped>) -> String { self.shaped.iter().find(|(_, v)| Rc::ptr_eq(&v.0, r)).map(|(k, _)| k.0.chars().take(40).collect()).unwrap_or_default() }
    pub fn width(&mut self, s: &str, st: Style) -> f32 { self.shape(s, st, None).w }
    /// Shorten with an ellipsis so the run fits `max`.
    pub fn fit(&mut self, s: &str, st: Style, max: f32) -> Rc<Shaped> {
        let full = self.shape(s, st, None);
        if full.w <= max || s.is_empty() { return full; }
        let dots = self.width("…", st);
        let end = full.glyphs.iter().take_while(|g| g.x + g.w + dots <= max).last().map(|g| g.at as usize).unwrap_or(0);
        let mut end = end.min(s.len());
        while !s.is_char_boundary(end) { end -= 1; }
        self.shape(&format!("{}…", s[..end].trim_end()), st, None)
    }
    pub fn cell(&mut self, g: &mut Gfx, key: CacheKey) -> Option<Cell> {
        if let Some(c) = self.cells.get(&key) { return *c; }
        let k = self.scale;
        let c = self.sc.get_image_uncached(&mut self.fs, key).filter(|i| i.placement.width > 0).map(|i| {
            let (w, h) = (i.placement.width, i.placement.height);
            let color = i.content == SwashContent::Color;
            let px: Vec<u8> = match i.content {
                SwashContent::Mask => i.data.iter().flat_map(|a| [255, 255, 255, *a]).collect(),
                SwashContent::SubpixelMask => i.data.chunks_exact(4).flat_map(|c| [255, 255, 255, c[1]]).collect(),
                SwashContent::Color => i.data.chunks_exact(4).flat_map(|c| { let a = c[3] as u32; [(c[0] as u32 * a / 255) as u8, (c[1] as u32 * a / 255) as u8, (c[2] as u32 * a / 255) as u8, c[3]] }).collect(),
            };
            // One clear pixel all round keeps bilinear sampling clean when glyphs move or scale.
            let (pw, ph) = (w + 2, h + 2);
            let mut pad = vec![0u8; (pw * ph * 4) as usize];
            for y in 0..h as usize { let d = ((y + 1) * pw as usize + 1) * 4; pad[d..d + w as usize * 4].copy_from_slice(&px[y * w as usize * 4..(y + 1) * w as usize * 4]); }
            if !color { for p in pad.chunks_exact_mut(4) { p[0] = 255; p[1] = 255; p[2] = 255; } }
            Cell { uv: g.atlas_put(pw, ph, &pad, color), off: [(i.placement.left - 1) as f32 / k, (-i.placement.top - 1) as f32 / k], size: [pw as f32 / k, ph as f32 / k], color }
        });
        if g.atlas_epoch != self.epoch { self.epoch = g.atlas_epoch; self.cells.clear(); self.halos.clear(); self.icons.clear(); }
        self.cells.insert(key, c);
        c
    }
    /// The same letter as soft light, `soft` logical px wide. Blurred once at a quarter of the size, then only scaled up.
    pub fn halo(&mut self, g: &mut Gfx, key: CacheKey, soft: f32) -> Option<Cell> {
        let k = self.scale;
        let hk = (key, (soft * 4.0) as u32);
        if let Some(c) = self.halos.get(&hk) { return *c; }
        const Q: usize = 4;
        let rad = ((soft * k / Q as f32 / 2.0).round() as usize).clamp(1, 24);
        let c = self.sc.get_image_uncached(&mut self.fs, key).filter(|i| i.placement.width > 0 && i.content != SwashContent::Color).map(|i| {
            let (w, h) = (i.placement.width as usize, i.placement.height as usize);
            let step = if i.content == SwashContent::Mask { 1 } else { 4 };
            let m = rad * 3 + 1;
            let (pw, ph) = (w.div_ceil(Q) + 2 * m, h.div_ceil(Q) + 2 * m);
            let mut v = vec![0f32; pw * ph];
            for y in 0..h { for x in 0..w { v[(y / Q + m) * pw + x / Q + m] += i.data[(y * w + x) * step + step / 2] as f32 / (Q * Q) as f32; } }
            // Three box passes each way are as good as a Gaussian.
            let mut o = v.clone();
            let n = (2 * rad + 1) as f32;
            for _ in 0..3 {
                for y in 0..ph { let mut sum: f32 = v[y * pw..y * pw + rad.min(pw)].iter().sum(); for x in 0..pw { if x + rad < pw { sum += v[y * pw + x + rad]; } if x > rad { sum -= v[y * pw + x - rad - 1]; } o[y * pw + x] = sum / n; } }
                for x in 0..pw { let mut sum: f32 = (0..rad.min(ph)).map(|y| o[y * pw + x]).sum(); for y in 0..ph { if y + rad < ph { sum += o[(y + rad) * pw + x]; } if y > rad { sum -= o[(y - rad - 1) * pw + x]; } v[y * pw + x] = sum / n; } }
            }
            let px: Vec<u8> = v.iter().flat_map(|a| [255, 255, 255, a.clamp(0.0, 255.0) as u8]).collect();
            let q = Q as f32;
            Cell { uv: g.atlas_put(pw as u32, ph as u32, &px, false), off: [(i.placement.left as f32 - m as f32 * q) / k, (-i.placement.top as f32 - m as f32 * q) / k], size: [pw as f32 * q / k, ph as f32 * q / k], color: false }
        });
        if g.atlas_epoch != self.epoch { self.epoch = g.atlas_epoch; self.cells.clear(); self.halos.clear(); self.icons.clear(); }
        self.halos.insert(hk, c);
        c
    }
    /// Rasterise an SVG into the atlas at `size` logical px.
    pub fn svg(&mut self, g: &mut Gfx, id: usize, src: &str, size: f32, color: bool) -> Cell {
        let px = (size * self.scale).round().max(1.0) as u32;
        if let Some(c) = self.icons.get(&(id, px)) { return *c; }
        let tree = resvg::usvg::Tree::from_str(src, &Default::default()).expect("built-in svg");
        let s = px as f32 / tree.size().width();
        let h = (tree.size().height() * s).ceil().max(1.0) as u32;
        let mut pm = resvg::tiny_skia::Pixmap::new(px, h).unwrap();
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(s, s), &mut pm.as_mut());
        let mut d = pm.take();
        if !color { for p in d.chunks_exact_mut(4) { p[0] = 255; p[1] = 255; p[2] = 255; } }
        let c = Cell { uv: g.atlas_put(px, h, &d, color), off: [0.0; 2], size: [px as f32 / self.scale, h as f32 / self.scale], color };
        if g.atlas_epoch != self.epoch { self.epoch = g.atlas_epoch; self.cells.clear(); self.halos.clear(); self.icons.clear(); }
        self.icons.insert((id, px), c);
        c
    }
}
