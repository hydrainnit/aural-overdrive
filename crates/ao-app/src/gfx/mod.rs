//! GPU renderer. The interface is one ordered list of instances drawn in three layers:
//! content, then a blurred copy of it for glass, then chrome and overlays on top.
pub mod text;
use bytemuck::{Pod, Zeroable};
use image::RgbaImage;
use std::{borrow::Cow, collections::HashMap};
use wgpu::*;

pub type Rgba = [f32; 4];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default, Debug)]
pub struct Inst { pub rect: [f32; 4], pub clip: [f32; 4], pub uv: [f32; 4], pub c0: Rgba, pub c1: Rgba, pub edge: [f32; 4], pub k: [f32; 4], pub ex: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct Frame { pub size: [f32; 2], pub scale: f32, pub time: f32, pub audio: [f32; 4], pub pal: [[f32; 4]; 4], pub bg: Rgba, pub ink: Rgba, pub accent: Rgba, pub misc: [f32; 4], pub amb: [f32; 4], pub opt: [f32; 4], pub mask: [f32; 4], pub mask2: [f32; 4] }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pass { Quads, Vis }
#[derive(Default)]
pub struct DrawList { pub inst: Vec<Inst>, /** (pipeline, layer, start, end) */ pub runs: Vec<(Pass, u8, u32, u32)>, pub layer: u8 }
impl DrawList {
    pub fn clear(&mut self) { self.inst.clear(); self.runs.clear(); self.layer = 0; }
    pub fn push(&mut self, pass: Pass, i: Inst) {
        let n = self.inst.len() as u32;
        self.inst.push(i);
        match self.runs.last_mut() { Some(r) if r.0 == pass && r.1 == self.layer && r.3 == n => r.3 = n + 1, _ => self.runs.push((pass, self.layer, n, n + 1)) }
    }
}

/// Letters need one byte a pixel; only the mark, emoji and the like are kept in colour. Both sheets start small and
/// grow when a screen asks for more, so nothing is set aside that is not used.
const LETTERS: (u32, u32) = (1024, 4096);
const PICTURES: (u32, u32) = (512, 2048);
/// Covers held at once: a step at a time, up to the most.
const STEP: u32 = 24;
const LAYERS: u32 = 96;
pub const THUMB: u32 = ao_library::art::THUMB;
pub const HERO: u32 = ao_library::art::FULL;
pub const FMT: TextureFormat = TextureFormat::Bgra8Unorm;
const AMB: TextureFormat = TextureFormat::Rgba16Float;
pub const HIST_ROWS: u32 = 256;

struct Sheet { t: Texture, size: u32, max: u32, bpp: u32, x: u32, y: u32, row: u32 }
impl Sheet {
    fn new(d: &Device, name: &str, (size, max): (u32, u32), bpp: u32) -> Sheet { Sheet { t: Self::make(d, name, size, bpp), size, max, bpp, x: 0, y: 0, row: 0 } }
    fn make(d: &Device, name: &str, size: u32, bpp: u32) -> Texture { tex(d, name, size, size, 1, 1, if bpp == 1 { TextureFormat::R8Unorm } else { TextureFormat::Rgba8Unorm }, TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING) }
    /// Where a cell of this size goes, or None when the sheet is full.
    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if self.x + w > self.size { self.x = 0; self.y += self.row; self.row = 0; }
        if self.x + w > self.size || self.y + h > self.size { return None; }
        let at = (self.x, self.y);
        self.x += w; self.row = self.row.max(h);
        Some(at)
    }
    fn wipe(&mut self) { self.x = 0; self.y = 0; self.row = 0; }
    fn grow(&mut self, d: &Device) -> bool { if self.size >= self.max { return false; } self.size = (self.size * 2).min(self.max); self.t = Self::make(d, "sheet", self.size, self.bpp); true }
}

struct Sized { scene: TextureView, amb: TextureView, blur: [TextureView; 3], main: BindGroup, back: BindGroup, blur_src: [BindGroup; 5], w: u32, h: u32 }

pub struct Gfx {
    pub device: Device, pub queue: Queue,
    room: RenderPipeline, back: RenderPipeline, quad: RenderPipeline, quad_out: RenderPipeline, vis: RenderPipeline, vis_out: RenderPipeline, down: RenderPipeline, up: RenderPipeline, copy: RenderPipeline,
    main_l: BindGroupLayout, back_l: BindGroupLayout, blur_l: BindGroupLayout,
    ubuf: Buffer, ibuf: Buffer, icap: usize, smp: Sampler,
    letters: Sheet, pictures: Sheet, thumbs: Texture, layers: u32, hero: [Texture; 2], data: Texture, hist: Texture,
    pub atlas_epoch: u32,
    lru: HashMap<u64, (u32, u64)>, free: Vec<u32>, pub frame_no: u64,
    sized: Option<Sized>, bare: Option<BindGroup>, pub adapter: String,
}

fn tex(d: &Device, label: &str, w: u32, h: u32, layers: u32, mips: u32, format: TextureFormat, usage: TextureUsages) -> Texture {
    d.create_texture(&TextureDescriptor { label: Some(label), size: Extent3d { width: w, height: h, depth_or_array_layers: layers }, mip_level_count: mips, sample_count: 1, dimension: TextureDimension::D2, format, usage, view_formats: &[] })
}
fn view(t: &Texture) -> TextureView { t.create_view(&Default::default()) }

impl Gfx {
    pub fn new(instance: &Instance, surface: Option<&Surface>) -> Result<Self, String> {
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions { power_preference: PowerPreference::LowPower, compatible_surface: surface, force_fallback_adapter: false })).map_err(|e| format!("No usable graphics adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor { required_limits: Limits::downlevel_defaults().using_resolution(adapter.limits()), memory_hints: MemoryHints::MemoryUsage, ..Default::default() })).map_err(|e| e.to_string())?;
        let common = include_str!("common.wgsl");
        let sh = |n: &str, s: &str| device.create_shader_module(ShaderModuleDescriptor { label: Some(n), source: ShaderSource::Wgsl(Cow::Owned(s.into())) });
        let quad_m = sh("quad", &format!("{common}{}", include_str!("quad.wgsl")));
        let back_m = sh("backdrop", &format!("{common}{}", include_str!("backdrop.wgsl")));
        let blur_m = sh("blur", include_str!("blur.wgsl"));
        let vf = ShaderStages::VERTEX_FRAGMENT;
        let t2 = |b, dim, filt| BindGroupLayoutEntry { binding: b, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: filt }, view_dimension: dim, multisampled: false }, count: None };
        let u = BindGroupLayoutEntry { binding: 0, visibility: vf, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let s = |b| BindGroupLayoutEntry { binding: b, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None };
        use TextureViewDimension::{D2, D2Array};
        let lay = |n, e: &[BindGroupLayoutEntry]| device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some(n), entries: e });
        let main_l = lay("main", &[u, s(1), t2(2, D2, true), t2(3, D2, true), t2(4, D2, true), t2(5, D2Array, true), t2(6, D2, true), t2(7, D2, true), t2(8, D2, false), t2(9, D2, true), t2(10, D2, true)]);
        let back_l = lay("back", &[u, s(1), t2(2, D2, true), t2(3, D2, true)]);
        let blur_l = lay("blur", &[t2(0, D2, true), s(1)]);
        let attrs = vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4];
        let vb = [VertexBufferLayout { array_stride: std::mem::size_of::<Inst>() as u64, step_mode: VertexStepMode::Instance, attributes: &attrs }];
        let pipe = |label, m: &ShaderModule, l: &BindGroupLayout, vs, fs, inst: bool, format, blend: bool| {
            let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[l], push_constant_ranges: &[] });
            device.create_render_pipeline(&RenderPipelineDescriptor { label: Some(label), layout: Some(&layout),
                vertex: VertexState { module: m, entry_point: Some(vs), compilation_options: Default::default(), buffers: if inst { &vb } else { &[] } },
                primitive: PrimitiveState { topology: if inst { PrimitiveTopology::TriangleStrip } else { PrimitiveTopology::TriangleList }, ..Default::default() }, depth_stencil: None, multisample: Default::default(),
                fragment: Some(FragmentState { module: m, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(ColorTargetState { format, blend: blend.then_some(BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: ColorWrites::ALL })] }), multiview: None, cache: None })
        };
        let room = pipe("room", &quad_m, &main_l, "vs_full", "fs_room", false, FMT, false);
        let back = pipe("back", &back_m, &back_l, "vs", "fs", false, AMB, false);
        let quad = pipe("quad", &quad_m, &main_l, "vs", "fs", true, FMT, true);
        let vis = pipe("vis", &quad_m, &main_l, "vs", "fs_vis", true, FMT, true);
        let (quad_out, vis_out) = (quad.clone(), vis.clone());
        let down = pipe("down", &blur_m, &blur_l, "vs", "down", false, FMT, false);
        let up = pipe("up", &blur_m, &blur_l, "vs", "up", false, FMT, false);
        let copy = pipe("copy", &blur_m, &blur_l, "vs", "copy", false, FMT, false);
        let cs = TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING;
        let rgba = TextureFormat::Rgba8Unorm;
        let (letters, pictures) = (Sheet::new(&device, "letters", LETTERS, 1), Sheet::new(&device, "pictures", PICTURES, 4));
        let thumbs = Self::shelf(&device, STEP);
        let hero = [0, 1].map(|_| tex(&device, "hero", HERO, HERO, 1, 9, rgba, cs));
        let data = tex(&device, "data", 256, 2, 1, 1, TextureFormat::R32Float, cs);
        let hist = tex(&device, "hist", 256, HIST_ROWS, 1, 1, TextureFormat::R8Unorm, cs);
        let smp = device.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: FilterMode::Linear, address_mode_v: AddressMode::ClampToEdge, ..Default::default() });
        let ubuf = device.create_buffer(&BufferDescriptor { label: Some("frame"), size: std::mem::size_of::<Frame>() as u64, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let icap = 4096;
        let ibuf = Self::inst_buf(&device, icap);
        let info = adapter.get_info();
        Ok(Gfx { room, back, quad, quad_out, vis, vis_out, down, up, copy, main_l, back_l, blur_l, ubuf, ibuf, icap, smp, letters, pictures, thumbs, layers: STEP, hero, data, hist, atlas_epoch: 0, lru: HashMap::new(), free: (0..STEP).rev().collect(), frame_no: 0, sized: None, bare: None, adapter: format!("{} ({:?})", info.name, info.backend), device, queue })
    }
    fn inst_buf(d: &Device, n: usize) -> Buffer { d.create_buffer(&BufferDescriptor { label: Some("inst"), size: (n * std::mem::size_of::<Inst>()) as u64, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false }) }

    fn write(&self, t: &Texture, mip: u32, x: u32, y: u32, layer: u32, w: u32, h: u32, bpp: u32, px: &[u8]) {
        self.queue.write_texture(TexelCopyTextureInfo { texture: t, mip_level: mip, origin: Origin3d { x, y, z: layer }, aspect: TextureAspect::All }, px, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * bpp), rows_per_image: Some(h) }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    }
    /// Place an RGBA glyph or icon; returns its uv rect. A full sheet grows, or starts afresh at its largest.
    /// Two clear pixels go around it. A sheet is reused without being wiped, so a bare gap would hold bits of
    /// older letters, and smooth sampling at a cell's edge would draw them as hairlines around the text.
    pub fn atlas_put(&mut self, w: u32, h: u32, px: &[u8], color: bool) -> [f32; 4] {
        const M: u32 = 2;
        let (pw, ph) = (w + 2 * M, h + 2 * M);
        let max = if color { PICTURES.1 } else { LETTERS.1 };
        if w == 0 || h == 0 || pw > max || ph > max { return [0.0; 4]; }
        let (x, y) = loop {
            let s = if color { &mut self.pictures } else { &mut self.letters };
            if let Some(p) = s.place(pw, ph) { break p; }
            let grown = s.grow(&self.device);
            self.fresh(grown);
        };
        let s = if color { &self.pictures } else { &self.letters };
        let b = s.bpp as usize;
        let mut pad = vec![0u8; (pw * ph) as usize * b];
        for (i, r) in px.chunks_exact(w as usize * 4).take(h as usize).enumerate() {
            let d = ((i as u32 + M) * pw + M) as usize * b;
            if b == 4 { pad[d..d + r.len()].copy_from_slice(r); } else { for (o, p) in pad[d..].iter_mut().zip(r.chunks_exact(4)) { *o = p[3]; } }
        }
        self.write(&s.t, 0, x, y, 0, pw, ph, s.bpp, &pad);
        let a = s.size as f32;
        [(x + M) as f32 / a, (y + M) as f32 / a, (x + M + w) as f32 / a, (y + M + h) as f32 / a]
    }
    /// Forget every placed cell. `made`: a texture was replaced, so what points at the old one is made again.
    fn fresh(&mut self, made: bool) { self.letters.wipe(); self.pictures.wipe(); self.atlas_epoch += 1; if made { self.rebind(); } }
    fn rebind(&mut self) { self.bare = None; if let Some(mut s) = self.sized.take() { s.main = self.bind(&s.amb, &s.blur[0]); self.sized = Some(s); } }
    /// For the screenshot run: fill the sheets with solid pixels, the worst neighbours a letter can have.
    pub fn atlas_dirty(&self) { for s in [&self.letters, &self.pictures] { self.write(&s.t, 0, 0, 0, 0, s.size, s.size, s.bpp, &vec![255; (s.size * s.size * s.bpp) as usize]); } }
    /// Between frames only: make room before a sheet overflows, so letters already placed in a frame are never overwritten.
    pub fn atlas_tidy(&mut self) {
        let d = self.device.clone();
        let (mut full, mut made) = (false, false);
        for s in [&mut self.letters, &mut self.pictures] { if s.y + s.row > s.size * 7 / 10 { full = true; made |= s.grow(&d); } }
        if full { self.fresh(made); }
        if self.frame_no % 1200 == 1199 { self.thumbs_trim(); }
    }
    /// The window is out of sight: let go of everything that is as large as the window. It is made again when it returns.
    pub fn rest(&mut self) { self.sized = None; }

    fn shelf(d: &Device, n: u32) -> Texture { tex(d, "thumbs", THUMB, THUMB, n, 4, TextureFormat::Rgba8Unorm, TextureUsages::COPY_DST | TextureUsages::COPY_SRC | TextureUsages::TEXTURE_BINDING) }
    /// Move the covers to a texture with room for `n`, most recently drawn first.
    fn thumbs_to(&mut self, n: u32) {
        let new = Self::shelf(&self.device, n);
        let mut v: Vec<(u64, u32, u64)> = self.lru.iter().map(|(k, x)| (*k, x.0, x.1)).collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.2));
        v.truncate(n as usize);
        let mut e = self.device.create_command_encoder(&Default::default());
        self.lru.clear();
        for (to, (k, from, at)) in v.iter().enumerate() {
            for m in 0..4 {
                let part = |t, z| TexelCopyTextureInfo { texture: t, mip_level: m, origin: Origin3d { x: 0, y: 0, z }, aspect: TextureAspect::All };
                e.copy_texture_to_texture(part(&self.thumbs, *from), part(&new, to as u32), Extent3d { width: THUMB >> m, height: THUMB >> m, depth_or_array_layers: 1 });
            }
            self.lru.insert(*k, (to as u32, *at));
        }
        self.queue.submit([e.finish()]);
        self.free = (v.len() as u32..n).rev().collect();
        self.thumbs = new; self.layers = n;
        self.rebind();
    }
    /// Give covers back that nothing has drawn for some time.
    fn thumbs_trim(&mut self) {
        let live = self.lru.values().filter(|x| x.1 + 3600 > self.frame_no).count() as u32;
        let n = (live + 4).next_multiple_of(STEP).clamp(STEP, LAYERS);
        if n < self.layers { self.thumbs_to(n); }
    }
    fn mips(&self, t: &Texture, layer: u32, n: u32, img: &RgbaImage) {
        let mut cur = Cow::Borrowed(img);
        for m in 0..n {
            self.write(t, m, 0, 0, layer, cur.width(), cur.height(), 4, cur.as_raw());
            if m + 1 < n {
                let (w, h) = (cur.width() / 2, cur.height() / 2);
                let (src, sw) = (cur.as_raw(), cur.width() as usize * 4);
                let mut o = Vec::with_capacity((w * h * 4) as usize);
                for y in 0..h as usize { for x in 0..w as usize { let i = y * 2 * sw + x * 8; for c in 0..4 { o.push(((src[i + c] as u32 + src[i + c + 4] as u32 + src[i + sw + c] as u32 + src[i + sw + c + 4] as u32 + 2) / 4) as u8); } } }
                cur = Cow::Owned(RgbaImage::from_raw(w, h, o).unwrap());
            }
        }
    }
    pub fn thumb(&mut self, key: u64) -> Option<u32> { let f = self.frame_no; self.lru.get_mut(&key).map(|e| { e.1 = f; e.0 }) }
    pub fn thumb_put(&mut self, key: u64, img: &RgbaImage) {
        if self.lru.contains_key(&key) { return; }
        // A cover seen lately is worth more room rather than being loaded again.
        if self.free.is_empty() && self.layers < LAYERS && self.lru.values().map(|x| x.1).min().is_some_and(|f| f + 1800 > self.frame_no) { self.thumbs_to(self.layers + STEP); }
        let layer = match self.free.pop() { Some(l) => l, None => {
            // Evict the least recently drawn cover, never one from the last frames.
            let Some((&k, &(l, f))) = self.lru.iter().min_by_key(|(_, v)| v.1) else { return };
            if f + 4 > self.frame_no { return; }
            self.lru.remove(&k); l
        } };
        self.mips(&self.thumbs, layer, 4, img);
        self.lru.insert(key, (layer, self.frame_no));
    }
    pub fn hero_put(&self, slot: usize, img: &RgbaImage) { self.mips(&self.hero[slot], 0, 9, img); }
    pub fn data_put(&self, spec: &[f32; 256], peak: &[f32; 256]) { self.write(&self.data, 0, 0, 0, 0, 256, 1, 4, bytemuck::cast_slice(spec)); self.write(&self.data, 0, 0, 1, 0, 256, 1, 4, bytemuck::cast_slice(peak)); }
    pub fn hist_put(&self, row: u32, px: &[u8; 256]) { self.write(&self.hist, 0, 0, row % HIST_ROWS, 0, 256, 1, 1, px); }

    fn bind(&self, amb: &TextureView, blur: &TextureView) -> BindGroup {
        fn tv(b: u32, t: &TextureView) -> BindGroupEntry<'_> { BindGroupEntry { binding: b, resource: BindingResource::TextureView(t) } }
        let (ha, hb, at_v, da_v, hi_v) = (view(&self.hero[0]), view(&self.hero[1]), view(&self.letters.t), view(&self.data), view(&self.hist));
        let pi_v = view(&self.pictures.t);
        let th_v = self.thumbs.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..Default::default() });
        self.device.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.main_l, entries: &[BindGroupEntry { binding: 0, resource: self.ubuf.as_entire_binding() }, BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.smp) }, tv(2, &ha), tv(3, &hb), tv(4, &at_v), tv(5, &th_v), tv(6, amb), tv(7, blur), tv(8, &da_v), tv(9, &hi_v), tv(10, &pi_v)] })
    }
    fn resize(&mut self, w: u32, h: u32) {
        let d = &self.device;
        let ru = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let at = |n, k: u32, f| view(&tex(d, n, (w / k).max(1), (h / k).max(1), 1, 1, f, ru));
        let scene = at("scene", 1, FMT);
        let amb = at("amb", 4, AMB);
        let blur = [at("b4", 4, FMT), at("b8", 8, FMT), at("b16", 16, FMT)];
        let (ha, hb) = (view(&self.hero[0]), view(&self.hero[1]));
        fn tv(b: u32, t: &TextureView) -> BindGroupEntry<'_> { BindGroupEntry { binding: b, resource: BindingResource::TextureView(t) } }
        let ub = BindGroupEntry { binding: 0, resource: self.ubuf.as_entire_binding() };
        let sm = |b| BindGroupEntry { binding: b, resource: BindingResource::Sampler(&self.smp) };
        let main = self.bind(&amb, &blur[0]);
        let back = d.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.back_l, entries: &[ub, sm(1), tv(2, &ha), tv(3, &hb)] });
        let bg = |t: &TextureView| d.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.blur_l, entries: &[tv(0, t), sm(1)] });
        let blur_src = [bg(&scene), bg(&blur[0]), bg(&blur[1]), bg(&blur[2]), bg(&scene)];
        self.sized = Some(Sized { scene, amb, blur, main, back, blur_src, w, h });
    }

    pub fn render(&mut self, target: &TextureView, w: u32, h: u32, frame: &Frame, dl: &DrawList) {
        if self.sized.as_ref().map_or(true, |s| (s.w, s.h) != (w, h)) { self.resize(w, h); }
        self.frame_no += 1;
        if dl.inst.len() > self.icap { self.icap = dl.inst.len().next_power_of_two(); self.ibuf = Self::inst_buf(&self.device, self.icap); }
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(frame));
        self.queue.write_buffer(&self.ibuf, 0, bytemuck::cast_slice(&dl.inst));
        let s = self.sized.as_ref().unwrap();
        let mut e = self.device.create_command_encoder(&Default::default());
        let full = |e: &mut CommandEncoder, to: &TextureView, p: &RenderPipeline, b: &BindGroup| {
            let mut r = e.begin_render_pass(&RenderPassDescriptor { color_attachments: &[Some(RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store } })], ..Default::default() });
            r.set_pipeline(p); r.set_bind_group(0, b, &[]); r.draw(0..3, 0..1);
        };
        let runs = |r: &mut RenderPass, want: &dyn Fn(u8) -> bool, q: &RenderPipeline, v: &RenderPipeline| {
            r.set_vertex_buffer(0, self.ibuf.slice(..));
            for (p, layer, a, b) in &dl.runs { if want(*layer) { r.set_pipeline(if *p == Pass::Quads { q } else { v }); r.draw(0..4, *a..*b); } }
        };
        full(&mut e, &s.amb, &self.back, &s.back);
        {
            let mut r = e.begin_render_pass(&RenderPassDescriptor { label: Some("content"), color_attachments: &[Some(RenderPassColorAttachment { view: &s.scene, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store } })], ..Default::default() });
            r.set_bind_group(0, &s.main, &[]);
            r.set_pipeline(&self.room); r.draw(0..3, 0..1);
            runs(&mut r, &|l| l == 0, &self.quad, &self.vis);
        }
        full(&mut e, &s.blur[0], &self.down, &s.blur_src[0]);
        full(&mut e, &s.blur[1], &self.down, &s.blur_src[1]);
        full(&mut e, &s.blur[2], &self.down, &s.blur_src[2]);
        full(&mut e, &s.blur[1], &self.up, &s.blur_src[3]);
        full(&mut e, &s.blur[0], &self.up, &s.blur_src[2]);
        {
            let mut r = e.begin_render_pass(&RenderPassDescriptor { label: Some("chrome"), color_attachments: &[Some(RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store } })], ..Default::default() });
            r.set_pipeline(&self.copy); r.set_bind_group(0, &s.blur_src[4], &[]); r.draw(0..3, 0..1);
            r.set_bind_group(0, &s.main, &[]);
            for l in 1..=3u8 { runs(&mut r, &|x| x == l, &self.quad_out, &self.vis_out); }
        }
        self.queue.submit([e.finish()]);
    }

    /// Draw only the interface, over nothing: for small windows with a transparent background.
    pub fn render_bare(&mut self, target: &TextureView, frame: &Frame, dl: &DrawList) {
        if self.bare.is_none() {
            let d = &self.device;
            let tiny = |f| view(&tex(d, "tiny", 1, 1, 1, 1, f, TextureUsages::TEXTURE_BINDING));
            let (amb, blur) = (tiny(AMB), tiny(FMT));
            self.bare = Some(self.bind(&amb, &blur));
        }
        self.frame_no += 1;
        if dl.inst.len() > self.icap { self.icap = dl.inst.len().next_power_of_two(); self.ibuf = Self::inst_buf(&self.device, self.icap); }
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(frame));
        self.queue.write_buffer(&self.ibuf, 0, bytemuck::cast_slice(&dl.inst));
        let mut e = self.device.create_command_encoder(&Default::default());
        {
            let mut r = e.begin_render_pass(&RenderPassDescriptor { label: Some("bare"), color_attachments: &[Some(RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store } })], ..Default::default() });
            r.set_bind_group(0, self.bare.as_ref().unwrap(), &[]);
            r.set_vertex_buffer(0, self.ibuf.slice(..));
            for (p, _, a, b) in &dl.runs { r.set_pipeline(if *p == Pass::Quads { &self.quad_out } else { &self.vis_out }); r.draw(0..4, *a..*b); }
        }
        self.queue.submit([e.finish()]);
    }

    /// Render off screen and read the pixels back (used by `--shots`).
    pub fn capture(&mut self, w: u32, h: u32, frame: &Frame, dl: &DrawList) -> RgbaImage { self.read(w, h, frame, dl, false) }
    pub fn capture_bare(&mut self, w: u32, h: u32, frame: &Frame, dl: &DrawList) -> RgbaImage { self.read(w, h, frame, dl, true) }
    fn read(&mut self, w: u32, h: u32, frame: &Frame, dl: &DrawList, bare: bool) -> RgbaImage {
        let t = tex(&self.device, "capture", w, h, 1, 1, FMT, TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC);
        if bare { self.render_bare(&view(&t), frame, dl); } else { self.render(&view(&t), w, h, frame, dl); }
        let row = (w * 4).next_multiple_of(256);
        let b = self.device.create_buffer(&BufferDescriptor { label: None, size: (row * h) as u64, usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut e = self.device.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(t.as_image_copy(), TexelCopyBufferInfo { buffer: &b, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, Extent3d { width: w, height: h, depth_or_array_layers: 1 });
        self.queue.submit([e.finish()]);
        b.slice(..).map_async(MapMode::Read, |_| {});
        let _ = self.device.poll(PollType::wait_indefinitely());
        let m = b.slice(..).get_mapped_range();
        RgbaImage::from_fn(w, h, |x, y| { let i = (y * row + x * 4) as usize; image::Rgba([m[i + 2], m[i + 1], m[i], if bare { m[i + 3] } else { 255 }]) })
    }
}

#[cfg(test)]
mod tests {
    /// Windows draws through Direct3D, so every shader has to survive the trip to HLSL.
    #[test]
    fn shaders_translate_to_direct3d() {
        let common = include_str!("common.wgsl");
        for (n, s) in [("quad", format!("{common}{}", include_str!("quad.wgsl"))), ("backdrop", format!("{common}{}", include_str!("backdrop.wgsl"))), ("blur", include_str!("blur.wgsl").to_string())] {
            let m = naga::front::wgsl::parse_str(&s).unwrap_or_else(|e| panic!("{n}: {}", e.emit_to_string(&s)));
            let i = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&m).unwrap_or_else(|e| panic!("{n}: {e:?}"));
            let (mut out, opt) = (String::new(), naga::back::hlsl::Options { shader_model: naga::back::hlsl::ShaderModel::V5_1, fake_missing_bindings: true, ..Default::default() });
            naga::back::hlsl::Writer::new(&mut out, &opt, &Default::default()).write(&m, &i, None).unwrap_or_else(|e| panic!("{n}: {e}"));
            assert!(out.len() > 500);
        }
    }
}
