//! The two small models: one finds the person, one judges how far away things are. Both run on this PC only.
use crate::gpu::{DEPTH, PERSON};
use anyhow::{Result, anyhow};
use ort::{ep, session::{Session, builder::GraphOptimizationLevel}, value::TensorRef};

static PERSON_MODEL: &[u8] = include_bytes!("../models/person.onnx");
static DEPTH_MODEL: &[u8] = include_bytes!("../models/depth.onnx");

struct Net { s: Session, name: String, size: (u32, u32) }
impl Net {
    fn load(bytes: &[u8], size: (u32, u32), gpu: bool) -> Result<Self> {
        let e = |e: ort::Error<_>| anyhow!("{e}"); let mut b = Session::builder(hush_engine::spectral::runtime()?)?.with_optimization_level(GraphOptimizationLevel::Level3).map_err(e)?;
        for (n, v) in [("batch_size", 1), ("height", size.1 as i64), ("width", size.0 as i64)] { b = b.with_dimension_override(n, v).map_err(e)?; }
        b = if gpu { b.with_memory_pattern(false).map_err(e)?.with_parallel_execution(false).map_err(e)?.with_intra_threads(1).map_err(e)?.with_execution_providers([ep::DirectML::default().with_performance_preference(ep::directml::PerformancePreference::HighPerformance).build().error_on_failure()]).map_err(e)? } else { b.with_intra_threads(4).map_err(e)? };
        let s = b.commit_from_memory(bytes)?; let name = s.inputs()[0].name().to_string(); let mut n = Self { s, name, size };
        // The first run compiles; do it before anyone is on camera.
        n.run(&vec![0.0; (size.0 * size.1 * 3) as usize], |_| ())?; Ok(n)
    }
    fn run<T>(&mut self, x: &[f32], f: impl FnOnce(&[f32]) -> T) -> Result<T> { let out = self.s.run(ort::inputs![self.name.as_str() => TensorRef::from_array_view(([1usize, 3, self.size.1 as usize, self.size.0 as usize], x))?])?; Ok(f(out[0].try_extract_tensor::<f32>()?.1)) }
}

pub struct Seer { person: Net, depth: Option<Net>, pub on_gpu: bool, mask: Vec<f32>, far: Vec<f32>, range: Option<(f32, f32)>, pub near: f32 }
impl Seer {
    pub fn load(depth: bool) -> Result<Self> {
        let (person, on_gpu) = match Net::load(PERSON_MODEL, PERSON, true) { Ok(n) => (n, true), Err(e) => { log::warn!("person model on the processor: {e}"); (Net::load(PERSON_MODEL, PERSON, false)?, false) } };
        // Depth is too slow without a graphics card, and blur works without it.
        let depth = if depth && on_gpu { Net::load(DEPTH_MODEL, DEPTH, true).map_err(|e| log::warn!("depth model: {e}")).ok() } else { None };
        Ok(Self { person, depth, on_gpu, mask: vec![], far: vec![], range: None, near: 0.7 })
    }
    pub fn has_depth(&self) -> bool { self.depth.is_some() }
    /// Outline of the person, 0 to 255. Settles small flicker without trailing behind real movement.
    pub fn person(&mut self, x: &[f32], out: &mut Vec<u8>) -> Result<()> {
        let old = &mut self.mask; self.person.run(x, |m| { if old.len() != m.len() { *old = m.to_vec(); } for (o, n) in old.iter_mut().zip(m) { let d = (n - *o).abs(); *o += (n - *o) * (0.35 + 2.0 * d).min(1.0); } out.clear(); out.extend(old.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)); })
    }
    /// Closeness, 0 to 255, on a scale that holds still from picture to picture.
    pub fn depth(&mut self, x: &[f32], out: &mut Vec<u8>) -> Result<()> {
        let Some(net) = &mut self.depth else { return Ok(()) }; let (far, range, mask, near) = (&mut self.far, &mut self.range, &self.mask, &mut self.near);
        net.run(x, |d| {
            let mut s: Vec<f32> = d.iter().step_by(37).copied().collect(); s.sort_by(f32::total_cmp); let (lo, hi) = (s[s.len() / 50], s[s.len() - 1 - s.len() / 50]);
            let r = range.map_or((lo, hi), |r| (r.0 + (lo - r.0) * 0.1, r.1 + (hi - r.1) * 0.1)); *range = Some(r); if far.len() != d.len() { *far = vec![0.0; d.len()]; for (f, v) in far.iter_mut().zip(d) { *f = (v - r.0) / (r.1 - r.0).max(1e-3); } }
            for (f, v) in far.iter_mut().zip(d) { *f += (((v - r.0) / (r.1 - r.0).max(1e-3)).clamp(0.0, 1.0) - *f) * 0.4; }
            let (w, h) = (DEPTH.0 as usize, DEPTH.1 as usize); let mut on = vec![]; if mask.len() == (PERSON.0 * PERSON.1) as usize { for y in (0..h).step_by(4) { for x in (0..w).step_by(4) { if mask[(y * PERSON.1 as usize / h) * PERSON.0 as usize + x * PERSON.0 as usize / w] > 0.9 { on.push(far[y * w + x]); } } } }
            if on.len() > 30 { on.sort_by(f32::total_cmp); *near += (on[on.len() / 2] - *near) * 0.2; }
            out.clear(); out.extend(far.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
        })
    }
    pub fn mask(&self) -> &[f32] { &self.mask }
}
