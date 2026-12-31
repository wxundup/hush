//! Runs the picture path on the graphics card. One `Gpu` per app, one `Path` per camera size.
use anyhow::{Result, anyhow};
use std::{borrow::Cow, collections::HashMap, sync::{Arc, Mutex, mpsc}, time::Duration};
use wgpu::*;

pub const PERSON: (u32, u32) = (512, 288);
pub const DEPTH: (u32, u32) = (392, 224);
pub const TILES: (usize, usize) = (64, 36);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input { Rgba, Nv12, Yuy2,
    /// Brightness and two color planes of this size, as decoded from JPEG.
    Planes(u32, u32) }
impl Input { pub fn bytes(self, w: u32, h: u32) -> usize { let n = (w * h) as usize; match self { Input::Rgba => n * 4, Input::Nv12 => n * 3 / 2, Input::Yuy2 => n * 2, Input::Planes(a, b) => n + 2 * (a * b) as usize } } }

/// Matches `P` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Params { pub src: [f32; 2], pub out: [f32; 2], pub view: [f32; 4], pub noise: [f32; 4], pub a: [f32; 4], pub gain: [f32; 4], pub b: [f32; 4], pub c: [f32; 4], pub shadow: [f32; 4], pub high: [f32; 4], pub lens: [f32; 4], pub d: [f32; 4], pub e: [f32; 4], pub face: [f32; 4], pub more: [f32; 4] }

struct Pass { pipe: ComputePipeline, layout: BindGroupLayout, inputs: usize, buffer: u32 }
pub struct Gpu { pub device: Device, pub queue: Queue, pub name: String, samp: Sampler, passes: HashMap<&'static str, Pass> }

/// name, entry point, input pictures, buffer slot instead of an output picture (0 for none), constants
type Row = (&'static str, &'static str, usize, u32, &'static [(&'static str, f64)]);
const PASSES: &[Row] = &[
    ("ingest-rgba", "ingest", 3, 0, &[("FORMAT", 0.0)]), ("ingest-nv12", "ingest", 3, 0, &[("FORMAT", 1.0)]), ("ingest-yuy2", "ingest", 3, 0, &[("FORMAT", 2.0)]), ("ingest-planes", "ingest", 3, 0, &[("FORMAT", 3.0)]),
    ("shrink", "shrink", 1, 0, &[]), ("flow16", "flow", 3, 0, &[("STEP", 16.0), ("MODE", 0.0)]), ("flow8", "flow", 3, 0, &[("STEP", 8.0), ("MODE", 1.0)]), ("flow4", "flow", 3, 0, &[("STEP", 4.0), ("MODE", 1.0)]), ("polish", "polish", 3, 0, &[]), ("follow1", "follow", 2, 0, &[("STEP", 2.0)]), ("follow2", "follow", 2, 0, &[("STEP", 1.0)]), ("verify", "verify", 3, 0, &[]),
    ("temporal", "temporal", 3, 0, &[]), ("spatial1", "spatial", 1, 0, &[("STEP", 1.0), ("MODE", 0.0)]), ("spatial2", "spatial", 1, 0, &[("STEP", 2.0), ("MODE", 1.0)]),
    ("stats", "stats", 2, 9, &[]), ("person", "small", 1, 9, &[("MODE", 0.0)]), ("depth", "small", 1, 9, &[("MODE", 1.0)]),
    ("outline", "outline", 2, 0, &[]), ("crop", "crop", 1, 8, &[]), ("carry", "carry", 2, 0, &[]), ("enlarge", "enlarge", 4, 0, &[]), ("detail", "detail", 2, 0, &[]), ("behind", "behind", 3, 0, &[]), ("bokeh", "bokeh", 1, 0, &[]), ("settle", "settle", 1, 0, &[]),
    ("bright", "bloom", 1, 0, &[("MODE", 0.0)]), ("bloom1", "bloom", 1, 0, &[("MODE", 1.0), ("STEP", 1.5)]), ("bloom2", "bloom", 1, 0, &[("MODE", 1.0), ("STEP", 4.0)]),
    ("finish", "finish", 4, 0, &[]), ("between", "between", 3, 0, &[]), ("nv12", "nv12", 1, 8, &[]), ("yuy2", "yuy2", 1, 8, &[]), ("preview", "preview", 2, 8, &[]), ("paint", "paint", 2, 0, &[]), ("rgb24", "rgb24", 2, 8, &[]),
];

impl Gpu {
    pub fn new() -> Result<Arc<Self>> {
        let mut d = InstanceDescriptor::new_without_display_handle(); d.backends = Backends::DX12; let instance = Instance::new(d);
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions { power_preference: PowerPreference::HighPerformance, ..Default::default() })).map_err(|e| anyhow!("Hush needs a graphics card that supports DirectX 12: {e}"))?;
        let info = adapter.get_info(); 
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor { label: Some("hush camera"), required_limits: adapter.limits(), memory_hints: /* Small blocks would mean new memory for every picture, 9 ms more at 1080p. */ MemoryHints::Performance, ..Default::default() }))?;
        let module = device.create_shader_module(ShaderModuleDescriptor { label: Some("camera"), source: ShaderSource::Wgsl(match std::env::var("HUSH_SHADER") { Ok(f) if cfg!(debug_assertions) || cfg!(feature = "tuning") => Cow::Owned(std::fs::read_to_string(f)?), _ => Cow::Borrowed(include_str!("shader.wgsl")) }) });
        let samp = device.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..Default::default() });
        // Compiling is slow and each pass stands alone, so they all go at once.
        let passes = std::thread::scope(|s| {
            let all: Vec<_> = PASSES.iter().map(|&(name, entry, inputs, buffer, constants)| { let (device, module) = (&device, &module); s.spawn(move || {
                let mut e: Vec<BindGroupLayoutEntry> = (0..inputs as u32).map(|i| entry_of(i, BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension: TextureViewDimension::D2, multisampled: false })).collect();
                e.push(entry_of(6, BindingType::Sampler(SamplerBindingType::Filtering))); e.push(entry_of(7, BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }));
                e.push(if buffer == 0 { entry_of(5, BindingType::StorageTexture { access: StorageTextureAccess::WriteOnly, format: TextureFormat::Rgba16Float, view_dimension: TextureViewDimension::D2 }) } else { entry_of(buffer, BindingType::Buffer { ty: BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None }) });
                let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some(name), entries: &e });
                let pl = device.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some(name), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
                let pipe = device.create_compute_pipeline(&ComputePipelineDescriptor { label: Some(name), layout: Some(&pl), module, entry_point: Some(entry), compilation_options: PipelineCompilationOptions { constants, ..Default::default() }, cache: None });
                (name, Pass { pipe, layout, inputs, buffer })
            }) }).collect();
            all.into_iter().map(|t| t.join().map_err(|_| anyhow!("a picture step did not compile"))).collect::<Result<HashMap<_, _>>>()
        })?;
        log::info!("camera graphics: {} ({:?})", info.name, info.backend);
        Ok(Arc::new(Self { device, queue, name: info.name, samp, passes }))
    }
    fn texture(&self, w: u32, h: u32, format: TextureFormat) -> Tex {
        let plain = format != TextureFormat::Rgba16Float;
        let t = self.device.create_texture(&TextureDescriptor { label: None, size: Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2, format, usage: TextureUsages::TEXTURE_BINDING | if plain { TextureUsages::COPY_DST } else { TextureUsages::STORAGE_BINDING }, view_formats: &[] });
        Tex { v: t.create_view(&Default::default()), t, w: w.max(1), h: h.max(1) }
    }
    fn half(&self, w: u32, h: u32) -> Tex { self.texture(w, h, TextureFormat::Rgba16Float) }
    fn upload(&self, t: &Tex, bytes: &[u8], per: u32) { self.queue.write_texture(t.t.as_image_copy(), bytes, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(t.w * per), rows_per_image: None }, t.t.size()); }
    fn uniform(&self, p: &Params) -> Buffer { let b = self.device.create_buffer(&BufferDescriptor { label: None, size: size_of::<Params>() as u64, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false }); self.queue.write_buffer(&b, 0, bytemuck::bytes_of(p)); b }
    fn wait(&self) -> Result<()> { self.device.poll(PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(5)) }).map(|_| ()).map_err(|e| anyhow!("the graphics card stopped answering: {e}")) }
}
fn entry_of(binding: u32, ty: BindingType) -> BindGroupLayoutEntry { BindGroupLayoutEntry { binding, visibility: ShaderStages::COMPUTE, ty, count: None } }

/// A picture from another program, ready to lie on top of the camera.
pub struct Picture(Tex);
impl Gpu {
    /// `rgba` with its color already multiplied by its opacity.
    pub fn picture(&self, w: u32, h: u32, rgba: &[u8]) -> Picture { let t = self.texture(w, h, TextureFormat::Rgba8Unorm); self.upload(&t, rgba, 4); Picture(t) }
    pub fn refill(&self, p: &Picture, w: u32, h: u32, rgba: &[u8]) -> bool { let same = (p.0.w, p.0.h) == (w, h); if same { self.upload(&p.0, rgba, 4); } same }
}
/// One layer: the picture, where it goes in parts of the whole, and its opacity.
pub type Laid<'a> = (&'a Picture, [f32; 4], f32);

struct Tex { t: Texture, v: TextureView, w: u32, h: u32 }
/// Results on the card, and the copy the processor can read.
struct Out { store: Buffer, read: Buffer, size: u64, ready: (mpsc::Sender<bool>, Mutex<mpsc::Receiver<bool>>) }
impl Out {
    fn new(g: &Gpu, size: u64) -> Self { let size = size.next_multiple_of(4); let b = |usage| g.device.create_buffer(&BufferDescriptor { label: None, size, usage, mapped_at_creation: false }); Self { store: b(BufferUsages::STORAGE | BufferUsages::COPY_SRC), read: b(BufferUsages::MAP_READ | BufferUsages::COPY_DST), size, ready: { let (a, b) = mpsc::channel(); (a, Mutex::new(b)) } } }
    fn fetch(&self, e: &mut CommandEncoder) { e.copy_buffer_to_buffer(&self.store, 0, &self.read, 0, self.size); }
    fn ask(&self) { let t = self.ready.0.clone(); self.read.map_async(MapMode::Read, .., move |r| { let _ = t.send(r.is_ok()); }); }
    /// Two threads wait for the card, and either of them may be the one that hears this buffer is ready.
    fn take<T>(&self, f: impl FnOnce(&[u8]) -> T) -> Result<T> { if !self.ready.1.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap_or(false) { return Err(anyhow!("the graphics card did not hand back the picture")); } let r = { let v = self.read.get_mapped_range(..).map_err(|e| anyhow!("{e}"))?; f(&v) }; self.read.unmap(); Ok(r) }
}

/// A finished picture on its way back from the graphics card. Can be waited for on another thread while the next one is made.
pub struct Parcel { g: Arc<Gpu>, out: Arc<Out> }
impl Parcel {
    /// Takes a buffer nobody is waiting for any more, or makes one.
    fn free(g: &Gpu, pool: &mut Vec<Arc<Out>>, size: u32) -> Arc<Out> { pool.retain(|o| o.size == size as u64); if let Some(o) = pool.iter().find(|o| Arc::strong_count(o) == 1) { return o.clone(); } let o = Arc::new(Out::new(g, size as u64)); pool.push(o.clone()); o }
    pub fn open(self, into: &mut Vec<u8>) -> Result<()> { self.g.wait()?; self.out.take(|b| { into.clear(); into.extend_from_slice(b); }) } }

pub struct Read { pub stats: Vec<f32>, pub person: Option<Vec<f32>>, pub depth: Option<Vec<f32>> }

pub struct Path {
    g: Arc<Gpu>, pub input: Input, pub src: (u32, u32), pub out: (u32, u32), first: bool, pub flip: usize, pub colors: crate::capture::Colors,
    up: [Tex; 3], raw: [Tex; 2], hist: [Tex; 2], now: [Tex; 4], before: [Tex; 4], flow: [Tex; 6], c1: Tex, clean: [Tex; 2], rough: Tex, moved: [Tex; 2], latest: Option<usize>, deep: Tex, outline: Tex, big: Tex, sharp: Tex, behind: Tex, bokeh: Tex, room: Tex, bloom: [Tex; 3], done: [Tex; 2], mid: Tex, over: [Tex; 2], top: Option<usize>, drawn: Tex, cut: Option<((u32, u32), Out)>, face: ([f32; 4], f32, bool),
    stats: Out, person: Out, depth: Out, send: Vec<Arc<Out>>, show: Vec<Arc<Out>>, reads: Vec<(u32, u32, Out)>, params: Params,
}
impl Path {
    pub fn new(g: Arc<Gpu>, input: Input, src: (u32, u32), out: (u32, u32)) -> Self {
        let (w, h) = src; let (ow, oh) = out; let level = |n: u32| g.half(w.div_ceil(n), h.div_ceil(n)); let pyramid = || [level(2), level(4), level(8), level(16)];
        let (byte, two, four) = (TextureFormat::R8Unorm, TextureFormat::Rg8Unorm, TextureFormat::Rgba8Unorm); let none = || g.texture(1, 1, byte);
        let up = match input { Input::Rgba => [g.texture(w, h, four), none(), none()], Input::Nv12 => [g.texture(w, h, byte), g.texture(w / 2, h / 2, two), none()], Input::Yuy2 => [g.texture(w / 2, h, four), none(), none()], Input::Planes(a, b) => [g.texture(w, h, byte), g.texture(a, b, byte), g.texture(a, b, byte)] };
        Self { up, raw: [g.half(w, h), g.half(w, h)], hist: [g.half(w, h), g.half(w, h)], now: pyramid(), before: pyramid(), flow: [level(16), level(8), level(4), level(4), level(4), level(4)], c1: g.half(w, h), clean: [g.half(w, h), g.half(w, h)],
            rough: g.texture(PERSON.0, PERSON.1, TextureFormat::R8Unorm), moved: [g.half(PERSON.0, PERSON.1), g.half(PERSON.0, PERSON.1)], latest: None, deep: g.texture(DEPTH.0, DEPTH.1, TextureFormat::R8Unorm), outline: g.half(w.min(1280), h.min(1280 * h / w)), big: g.half(ow, oh), sharp: g.half(ow, oh), behind: g.half(ow / 2, oh / 2), bokeh: g.half(ow / 2, oh / 2), room: g.half(ow / 2, oh / 2),
            bloom: [g.half(ow / 8, oh / 8), g.half(ow / 8, oh / 8), g.half(ow / 8, oh / 8)], done: [g.half(ow, oh), g.half(ow, oh)], mid: g.half(ow, oh), over: [g.half(1, 1), g.half(1, 1)], top: None, drawn: g.texture(1, 1, TextureFormat::R16Float), cut: None, face: ([0.0; 4], 0.0, false),
            stats: Out::new(&g, (TILES.0 * TILES.1 * 24) as u64), person: Out::new(&g, PERSON.0 as u64 * PERSON.1 as u64 * 12), depth: Out::new(&g, DEPTH.0 as u64 * DEPTH.1 as u64 * 12), send: vec![], show: vec![], reads: vec![], params: Params::default(), first: true, flip: 0, colors: Default::default(), g, input, src, out }
    }
    fn run(&self, e: &mut CommandEncoder, name: &'static str, uni: &Buffer, inputs: &[&Tex], out: &Tex) { self.go(e, name, uni, inputs, BindingResource::TextureView(&out.v), out.w, out.h) }
    fn go(&self, e: &mut CommandEncoder, name: &'static str, uni: &Buffer, inputs: &[&Tex], out: BindingResource, w: u32, h: u32) {
        let p = &self.g.passes[name]; debug_assert_eq!(p.inputs, inputs.len());
        let mut b: Vec<BindGroupEntry> = inputs.iter().enumerate().map(|(i, t)| BindGroupEntry { binding: i as u32, resource: BindingResource::TextureView(&t.v) }).collect();
        b.extend([BindGroupEntry { binding: 6, resource: BindingResource::Sampler(&self.g.samp) }, BindGroupEntry { binding: 7, resource: uni.as_entire_binding() }, BindGroupEntry { binding: if p.buffer == 0 { 5 } else { p.buffer }, resource: out }]);
        let group = self.g.device.create_bind_group(&BindGroupDescriptor { label: Some(name), layout: &p.layout, entries: &b });
        let mut c = e.begin_compute_pass(&ComputePassDescriptor { label: Some(name), timestamp_writes: None }); c.set_pipeline(&p.pipe); c.set_bind_group(0, &group, &[]); c.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1); drop(c);
        #[cfg(feature = "tuning")] if std::env::var_os("HUSH_TIMES").is_some() { let n = self.g.device.create_command_encoder(&Default::default()); let old = std::mem::replace(e, n); let _ = self.g.wait(); let t = std::time::Instant::now(); self.g.queue.submit([old.finish()]); let _ = self.g.wait(); eprintln!("T {name} {:.3}", t.elapsed().as_secs_f32() * 1000.0); }
    }
    /// First half: read the picture, follow motion, clean. Hands back small numbers and what the models need.
    pub fn begin(&mut self, bytes: &[u8], p: &Params, person: bool, depth: bool) -> Result<Read> {
        let (w, h) = (self.src.0 as usize, self.src.1 as usize); let need = self.input.bytes(self.src.0, self.src.1); if bytes.len() < need { return Err(anyhow!("the camera sent half a picture")); }
        match self.input { Input::Rgba | Input::Yuy2 => self.g.upload(&self.up[0], &bytes[..need], 4), Input::Nv12 => { self.g.upload(&self.up[0], &bytes[..w * h], 1); self.g.upload(&self.up[1], &bytes[w * h..need], 2); }
            Input::Planes(a, b) => { let c = (a * b) as usize; self.g.upload(&self.up[0], &bytes[..w * h], 1); self.g.upload(&self.up[1], &bytes[w * h..w * h + c], 1); self.g.upload(&self.up[2], &bytes[w * h + c..need], 1); } }
        self.flip ^= 1; let (a, b) = (self.flip, self.flip ^ 1);
        self.params = *p; self.params.src = [w as f32, h as f32]; self.params.out = [self.out.0 as f32, self.out.1 as f32]; self.params.e[1] = self.first as u8 as f32; self.params.e[2] = self.colors.hd as u8 as f32 + 2.0 * self.colors.full as u8 as f32; self.first = false;
        let u = self.g.uniform(&self.params); let mut e = self.g.device.create_command_encoder(&Default::default());
        let ingest = match self.input { Input::Rgba => "ingest-rgba", Input::Nv12 => "ingest-nv12", Input::Yuy2 => "ingest-yuy2", Input::Planes(..) => "ingest-planes" };
        self.run(&mut e, ingest, &u, &[&self.up[0], &self.up[1], &self.up[2]], &self.raw[a]);
        for (first, list) in [(&self.raw[a], &self.now), (&self.hist[b], &self.before)] { let mut from = first; for t in list { self.run(&mut e, "shrink", &u, &[from], t); from = t; } }
        self.run(&mut e, "flow16", &u, &[&self.now[3], &self.before[3], &self.now[3]], &self.flow[0]);
        self.run(&mut e, "flow8", &u, &[&self.now[2], &self.before[2], &self.flow[0]], &self.flow[1]);
        self.run(&mut e, "flow4", &u, &[&self.now[1], &self.before[1], &self.flow[1]], &self.flow[2]);
        self.run(&mut e, "polish", &u, &[&self.now[0], &self.before[0], &self.flow[2]], &self.flow[3]);
        self.run(&mut e, "follow1", &u, &[&self.flow[3], &self.now[1]], &self.flow[4]); self.run(&mut e, "follow2", &u, &[&self.flow[4], &self.now[1]], &self.flow[5]); self.run(&mut e, "verify", &u, &[&self.flow[5], &self.now[1], &self.before[1]], &self.flow[3]);
        self.run(&mut e, "temporal", &u, &[&self.raw[a], &self.hist[b], &self.flow[3]], &self.hist[a]);
        self.run(&mut e, "spatial1", &u, &[&self.hist[a]], &self.c1); self.run(&mut e, "spatial2", &u, &[&self.c1], &self.clean[self.flip]);
        self.go(&mut e, "stats", &u, &[&self.raw[a], &self.raw[b]], self.stats.store.as_entire_binding(), 64, 36); self.stats.fetch(&mut e);
        if person { self.go(&mut e, "person", &u, &[&self.clean[self.flip]], self.person.store.as_entire_binding(), PERSON.0, PERSON.1); self.person.fetch(&mut e); }
        if depth { self.go(&mut e, "depth", &u, &[&self.clean[self.flip]], self.depth.store.as_entire_binding(), DEPTH.0, DEPTH.1); self.depth.fetch(&mut e); }
        self.g.queue.submit([e.finish()]); self.stats.ask(); if person { self.person.ask(); } if depth { self.depth.ask(); }
        self.g.wait()?; let f = |b: &[u8]| bytemuck::pod_collect_to_vec::<u8, f32>(b);
        Ok(Read { stats: self.stats.take(f)?, person: if person { Some(self.person.take(f)?) } else { None }, depth: if depth { Some(self.depth.take(f)?) } else { None } })
    }
    pub fn set_person(&mut self, m: &[u8]) { self.g.upload(&self.rough, m, 1); self.latest = None; }
    /// In place of a new outline: the last one, moved along with the picture.
    pub fn keep_person(&mut self) {
        let to = self.latest.map_or(0, |k| k ^ 1); let u = self.g.uniform(&self.params); let mut e = self.g.device.create_command_encoder(&Default::default());
        self.run(&mut e, "carry", &u, &[self.person_now(), &self.flow[3]], &self.moved[to]); self.g.queue.submit([e.finish()]); self.latest = Some(to);
    }
    fn person_now(&self) -> &Tex { self.latest.map_or(&self.rough, |k| &self.moved[k]) }
    pub fn set_depth(&self, m: &[u8]) { self.g.upload(&self.deep, m, 1); }
    /// The part of the cleaned picture with the face, for the model that draws it: three planes of `n`.
    pub fn crop<T>(&mut self, at: [f32; 4], n: (u32, u32), f: impl FnOnce(&[crate::face::Half]) -> T) -> Result<T> {
        if self.cut.as_ref().is_none_or(|c| c.0 != n) { self.cut = Some((n, Out::new(&self.g, (n.0 * n.1 * 6) as u64))); } let o = &self.cut.as_ref().unwrap().1; let (w, h) = (self.src.0 as f32, self.src.1 as f32);
        let u = self.g.uniform(&Params { out: [n.0 as f32, n.1 as f32], view: [at[0] / w, at[1] / h, at[2] / w, at[3] / h], a: [(at[2] / n.0 as f32 - 0.01).ceil().max(1.0), 0.0, 0.0, 0.0], ..Default::default() }); let mut e = self.g.device.create_command_encoder(&Default::default());
        self.go(&mut e, "crop", &u, &[&self.clean[self.flip]], o.store.as_entire_binding(), n.0 / 2, n.1); o.fetch(&mut e); self.g.queue.submit([e.finish()]); o.ask(); self.g.wait()?; o.take(|b| f(bytemuck::cast_slice(b)))
    }
    /// The same part, drawn again at twice the size, and how much of it to show in the next `finish`.
    pub fn set_face(&mut self, at: [f32; 4], n: (u32, u32), x: &[crate::face::Half], weight: f32) {
        if (self.drawn.w, self.drawn.h) != (2 * n.0, 6 * n.1) { self.drawn = self.g.texture(2 * n.0, 6 * n.1, TextureFormat::R16Float); } self.g.upload(&self.drawn, bytemuck::cast_slice(x), 2); let (w, h) = (self.src.0 as f32, self.src.1 as f32); self.face = ([at[0] / w, at[1] / h, at[2] / w, at[3] / h], weight, false);
    }
    /// In place of a new one: what drawing the face added to the last picture, moved along with this one. Only right directly after a picture with `set_face`.
    pub fn keep_face(&mut self, weight: f32) { self.face.1 = weight; self.face.2 = true; }
    /// Second half: outline, enlarge, sharpen, lens and color.
    pub fn finish(&mut self, p: &Params) {
        self.top = None;
        let keep = self.params; self.params = *p; self.params.src = keep.src; self.params.out = keep.out; self.params.e[1] = keep.e[1]; self.params.e[2] = keep.e[2]; let (at, weight, old) = self.face; self.face.1 = 0.0; self.params.face = at; self.params.more = [weight, old as u8 as f32, 0.0, 0.0];
        let u = self.g.uniform(&self.params); let mut e = self.g.device.create_command_encoder(&Default::default()); let p = &self.params;
        if p.d[1] > 0.5 { self.run(&mut e, "outline", &u, &[&self.clean[self.flip], self.person_now()], &self.outline); }
        self.run(&mut e, "enlarge", &u, &[&self.clean[self.flip], &self.drawn, &self.flow[3], &self.clean[self.flip ^ 1]], &self.big); self.run(&mut e, "detail", &u, &[&self.big, &self.outline], &self.sharp);
        if p.b[0] > 0.5 { self.run(&mut e, "behind", &u, &[&self.big, &self.outline, &self.deep], &self.behind); self.run(&mut e, "bokeh", &u, &[&self.behind], &self.bokeh); self.run(&mut e, "settle", &u, &[&self.bokeh], &self.room); }
        if p.lens[0] > 0.0 { self.run(&mut e, "bright", &u, &[&self.big], &self.bloom[0]); self.run(&mut e, "bloom1", &u, &[&self.bloom[0]], &self.bloom[1]); self.run(&mut e, "bloom2", &u, &[&self.bloom[1]], &self.bloom[2]); }
        self.run(&mut e, "finish", &u, &[&self.sharp, &self.outline, &self.room, &self.bloom[2]], &self.done[self.flip]);
        self.g.queue.submit([e.finish()]);
    }
    /// Makes the picture halfway between the last two.
    pub fn between(&mut self) { self.top = None; let u = self.g.uniform(&self.params); let mut e = self.g.device.create_command_encoder(&Default::default()); self.run(&mut e, "between", &u, &[&self.done[self.flip], &self.done[self.flip ^ 1], &self.flow[3]], &self.mid); self.g.queue.submit([e.finish()]); }
    /// Lays pictures from other programs on top. What is exported or previewed next includes them.
    pub fn paint(&mut self, mid: bool, all: &[Laid]) {
        self.top = None; if all.is_empty() { return; } let (w, h) = self.out; if self.over[0].w != w || self.over[0].h != h { self.over = [self.g.half(w, h), self.g.half(w, h)]; }
        let mut e = self.g.device.create_command_encoder(&Default::default());
        for (i, (pic, place, opacity)) in all.iter().enumerate() {
            let looks = (pic.0.w as f32 / (w as f32 * place[2])).max(pic.0.h as f32 / (h as f32 * place[3])).ceil().clamp(1.0, 6.0);
            let mut p = Params { out: [w as f32, h as f32], view: *place, ..Default::default() }; p.a[0] = looks; p.e[3] = *opacity; let u = self.g.uniform(&p);
            let under = match self.top { Some(k) => &self.over[k], None => self.from(mid) }; let k = i & 1; self.run(&mut e, "paint", &u, &[under, &pic.0], &self.over[k]); self.top = Some(k);
        }
        self.g.queue.submit([e.finish()]);
    }
    /// The picture for another program, three bytes a pixel, without anything laid on top. `raw` is the camera as it came.
    pub fn pixels(&mut self, w: u32, h: u32, bgr: bool, raw: bool, out: &mut [u8]) -> Result<()> {
        let i = self.reads.iter().position(|r| (r.0, r.1) == (w, h)).unwrap_or_else(|| { if self.reads.len() > 7 { self.reads.remove(0); } self.reads.push((w, h, Out::new(&self.g, (w * h * 3) as u64))); self.reads.len() - 1 });
        let o = &self.reads[i].2; let mut p = self.params; let from = if raw { p.src[0] * p.view[2] } else { self.out.0 as f32 }; p.out = [w as f32, h as f32]; p.a[0] = (from / w as f32 - 0.2).ceil().clamp(1.0, 6.0); p.a[1] = bgr as u8 as f32; p.d[3] = raw as u8 as f32;
        let u = self.g.uniform(&p); let mut e = self.g.device.create_command_encoder(&Default::default());
        self.go(&mut e, "rgb24", &u, &[&self.done[self.flip], &self.raw[self.flip]], o.store.as_entire_binding(), w / 4, h); o.fetch(&mut e); self.g.queue.submit([e.finish()]); o.ask(); self.g.wait()?; o.take(|b| out.copy_from_slice(&b[..out.len()]))
    }
    fn from(&self, mid: bool) -> &Tex { if let Some(k) = self.top { &self.over[k] } else if mid { &self.mid } else { &self.done[self.flip] } }
    /// Turns the finished picture into what the other app asked for.
    pub fn export(&mut self, mid: bool, pixel: crate::usbcam::Pixel, w: u32, h: u32, out: &mut Vec<u8>) -> Result<()> { self.ship(mid, pixel, w, h).open(out) }
    pub fn ship(&mut self, mid: bool, pixel: crate::usbcam::Pixel, w: u32, h: u32) -> Parcel {
        use crate::usbcam::Pixel::*; let (name, bytes, across) = match pixel { Yuy2 => ("yuy2", w * h * 2, w / 2), _ => ("nv12", w * h * 3 / 2, w / 4) };
        let o = Parcel::free(&self.g, &mut self.send, bytes); let mut p = self.params; p.out = [w as f32, h as f32]; let u = self.g.uniform(&p); let mut e = self.g.device.create_command_encoder(&Default::default());
        self.go(&mut e, name, &u, &[self.from(mid)], o.store.as_entire_binding(), across, h); o.fetch(&mut e); self.g.queue.submit([e.finish()]); o.ask(); Parcel { g: self.g.clone(), out: o }
    }
    /// RGBA for the window. Left of `wipe` shows the untouched camera.
    pub fn preview(&mut self, mid: bool, w: u32, h: u32, wipe: f32) -> Parcel {
        let o = Parcel::free(&self.g, &mut self.show, w * h * 4); let mut p = self.params; p.out = [w as f32, h as f32]; p.d[3] = wipe; let u = self.g.uniform(&p); let mut e = self.g.device.create_command_encoder(&Default::default());
        self.go(&mut e, "preview", &u, &[self.from(mid), &self.raw[self.flip]], o.store.as_entire_binding(), w, h); o.fetch(&mut e); self.g.queue.submit([e.finish()]); o.ask(); Parcel { g: self.g.clone(), out: o }
    }
}
