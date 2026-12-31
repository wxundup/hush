//! For 4K: finds the biggest face, and draws that part of the picture again at twice the size with a model that knows what hair and eyes look like.
//! Doing the whole picture this way takes far longer than the time between two pictures.
use crate::gpu::PERSON;
use anyhow::{Result, anyhow};
use ort::{ep, session::{Session, builder::{GraphOptimizationLevel, SessionBuilder}}, value::TensorRef};
use std::time::Instant;

static FIND: &[u8] = include_bytes!("../models/face.onnx");
static DRAW: &[u8] = include_bytes!("../models/face-detail.onnx");
/// Width and height of what the model draws, in pixels of the camera picture. Bigger costs more time.
pub const SIZES: [(u32, u32); 3] = [(288, 384), (384, 512), (480, 640)];
/// How much of the height of the picture it may cover. Above the largest model size the camera picture is made smaller first.
const HIGH: [u32; 7] = [384, 512, 640, 768, 896, 1088, 1440];
const WIDE: f32 = 0.75;
const FINDER: usize = 640;

pub type Half = half::f16;
/// Left, top, width and height in pixels of the camera picture.
pub type Rect = [f32; 4];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Doing { /// Not asked for, or not needed.
    #[default] Off, Loading, On, Nobody, /// This graphics card has no time left for it.
    Busy, Failed }

pub struct Face { find: Session, draw: Vec<Session>, pub spot: Spot }
impl Face {
    pub fn load() -> Result<Self> {
        let e = |e: ort::Error<_>| anyhow!("{e}"); let make = || Session::builder(hush_engine::spectral::runtime()?).and_then(|b| Ok(b.with_optimization_level(GraphOptimizationLevel::Level3)?)).map_err(|e| anyhow!("{e}"));
        let card = |b: SessionBuilder, m: &[u8]| -> Result<Session> { Ok(b.with_memory_pattern(false).map_err(e)?.with_parallel_execution(false).map_err(e)?.with_intra_threads(1).map_err(e)?.with_execution_providers([ep::DirectML::default().with_performance_preference(ep::directml::PerformancePreference::HighPerformance).build().error_on_failure()]).map_err(e)?.commit_from_memory(m)?) };
        let find = card(make()?, FIND)?; let draw = SIZES.iter().map(|&(w, h)| { let mut b = make()?; for (k, v) in [("batch_size", 1), ("height", h as i64), ("width", w as i64)] { b = b.with_dimension_override(k, v).map_err(e)?; } card(b, DRAW) }).collect::<Result<Vec<_>>>()?;
        let mut f = Self { find, draw, spot: Spot::default() };
        // The first run compiles; do it before anyone is on camera.
        f.find(&vec![0.0; (PERSON.0 * PERSON.1 * 3) as usize])?; for (i, (w, h)) in SIZES.iter().enumerate() { f.draw(i, &vec![Half::ZERO; (w * h * 3) as usize], &mut vec![])?; } Ok(f)
    }
    /// `x` is the small picture the person model gets, -1 to 1. Hands back the biggest face in parts of the picture.
    pub fn find(&mut self, x: &[f32]) -> Result<Option<Rect>> {
        let (w, h) = (PERSON.0 as usize, PERSON.1 as usize); let mut v = vec![0f32; FINDER * FINDER * 3];
        // This model reads blue first, 0 to 255.
        for c in 0..3 { for y in 0..h { let from = &x[((2 - c) * h + y) * w..][..w]; for (o, i) in v[(c * FINDER + y) * FINDER..][..w].iter_mut().zip(from) { *o = (i + 1.0) * 127.5; } } }
        let o = self.find.run(ort::inputs![TensorRef::from_array_view(([1usize, 3, FINDER, FINDER], &v[..]))?])?; let mut best: Option<(f32, Rect)> = None;
        for s in [8usize, 16, 32] {
            let get = |n: &str| -> Result<&[f32]> { Ok(o[format!("{n}_{s}").as_str()].try_extract_tensor::<f32>()?.1) }; let (cls, obj, bx) = (get("cls")?, get("obj")?, get("bbox")?); let across = FINDER / s;
            for i in 0..cls.len() { let score = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt(); if score < 0.7 { continue; } let b = &bx[i * 4..i * 4 + 4]; let k = s as f32;
                let (cx, cy, fw, fh) = (((i % across) as f32 + b[0]) * k, ((i / across) as f32 + b[1]) * k, b[2].exp() * k, b[3].exp() * k); let area = fw * fh * score;
                if best.is_none_or(|b| area > b.0) { best = Some((area, [(cx - fw / 2.0) / w as f32, (cy - fh / 2.0) / h as f32, fw / w as f32, fh / h as f32])); } }
        }
        Ok(best.map(|b| b.1))
    }
    /// Three planes in, three planes of twice the size out.
    pub fn draw(&mut self, size: usize, x: &[Half], out: &mut Vec<Half>) -> Result<()> { let (w, h) = (SIZES[size].0 as usize, SIZES[size].1 as usize); let o = self.draw[size].run(ort::inputs![TensorRef::from_array_view(([1usize, 3, h, w], x))?])?; out.clear(); out.extend_from_slice(o[0].try_extract_tensor::<Half>()?.1); Ok(()) }
}

/// Where the face is, held still enough that nobody sees the drawn part move, and how much time drawing it may take.
#[derive(Clone, Copy, Debug)]
pub struct Spot { at: Option<Rect>, misses: u32, pub weight: f32, part: Option<(u32, f32, f32)>, /// Sizes allowed on this graphics card; 0 is none.
    pub allowed: usize, cost: f32, load: f32, changed: Instant, wait: f32 }
impl Default for Spot { fn default() -> Self { Self { at: None, misses: 0, weight: 0.0, part: None, allowed: SIZES.len(), cost: 0.0, load: 0.0, changed: Instant::now(), wait: 5.0 } } }
impl Spot {
    pub fn seen(&self) -> bool { self.at.is_some() }
    /// Takes in what the finder saw in a picture of this size.
    pub fn see(&mut self, face: Option<Rect>, src: (u32, u32)) {
        let Some(f) = face else { self.misses += 1; if self.misses > 6 { self.at = None; } return }; self.misses = 0;
        let f = [f[0] * src.0 as f32, f[1] * src.1 as f32, f[2] * src.0 as f32, f[3] * src.1 as f32];
        self.at = Some(match self.at { None => f, Some(mut a) => { let off = ((f[0] + f[2] / 2.0 - a[0] - a[2] / 2.0).hypot(f[1] + f[3] / 2.0 - a[1] - a[3] / 2.0)) / a[3].max(1.0);
            // Another person who is now the biggest: start over there instead of gliding across the picture.
            if off > 1.2 { self.weight = 0.0; self.part = None; f } else { let k = (0.3 + off * 4.0).min(1.0); for i in 0..4 { a[i] += (f[i] - a[i]) * k; } a } } });
    }
    /// What to draw in this picture: which model size, and which part of the camera picture.
    pub fn part(&mut self, src: (u32, u32)) -> Option<(usize, Rect)> {
        self.weight = (self.weight + if self.at.is_some() && self.allowed > 0 { 0.15 } else { -0.15 }).clamp(0.0, 1.0); if self.weight == 0.0 { self.part = None; return None; }
        let most = (src.1 as f32).min(src.0 as f32 / WIDE);
        if let Some(a) = self.at {
            let want = (a[3] * 1.7).max(a[2] * 1.55 / WIDE); let fit = |v: f32| HIGH.iter().copied().find(|s| *s as f32 >= v).unwrap_or(HIGH[HIGH.len() - 1]);
            let high = match self.part { Some((s, ..)) if want <= s as f32 && fit(want * 1.12) >= s => s, _ => fit(want) }; let k = (high as f32).min(most);
            // A bit higher than the face itself, for the hair.
            let to = [a[0] + a[2] / 2.0 - k * WIDE / 2.0, a[1] + a[3] * 0.42 - k / 2.0];
            let (x, y) = match self.part { Some((s, x, y)) if s == high => { let ease = |p: f32, q: f32| { let d = q - p; let slack = k * 0.03; if d.abs() > slack { p + (d - slack * d.signum()) } else { p } }; (ease(x, to[0]), ease(y, to[1])) } _ => (to[0], to[1]) };
            self.part = Some((high, x, y));
        }
        let (high, x, y) = self.part?; let k = (high as f32).min(most).floor(); let w = (k * WIDE).floor(); let size = SIZES[..self.allowed.max(1)].iter().position(|s| s.1 as f32 >= k).unwrap_or(self.allowed.max(1) - 1);
        // Whole pixels, so the model sees a face that sits still as the same picture every time.
        Some((size, [x.round().clamp(0.0, src.0 as f32 - w), y.round().clamp(0.0, src.1 as f32 - k), w, k]))
    }
    /// Learns from how long a whole picture took, all in milliseconds, and makes room when the next one would come too late.
    pub fn time(&mut self, cost: f32, total: f32, budget: f32) {
        self.time_at(cost, total, budget, self.changed.elapsed().as_secs_f32());
    }
    fn time_at(&mut self, cost: f32, total: f32, budget: f32, since: f32) {
        if cost > 0.0 { self.cost = if self.cost == 0.0 { cost } else { self.cost + (cost - self.cost) * 0.1 }; } self.load = if self.load == 0.0 { total } else { self.load + (total - self.load) * 0.08 };
        if since < 1.5 { return; } let area = |n: usize| if n == 0 { 0.0 } else { (SIZES[n - 1].0 * SIZES[n - 1].1) as f32 };
        if self.load > budget * 0.93 && self.allowed > 0 { if since < self.wait * 2.0 { self.wait = (self.wait * 2.0).min(60.0); } self.allowed -= 1; }
        else if since > self.wait && self.allowed < SIZES.len() && self.load + self.cost.max(4.0) * (area(self.allowed + 1) / area(self.allowed.max(1)) - (self.allowed > 0) as u8 as f32) < budget * 0.78 { self.allowed += 1; }
        else { return; }
        log::info!("4K face: {:.1} of {budget:.1} ms, {:.1} of that for the face, so up to {} pixels", self.load, self.cost, if self.allowed == 0 { 0 } else { SIZES[self.allowed - 1].1 }); self.cost = 0.0; self.load = 0.0; self.changed = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HD: (u32, u32) = (1920, 1080);
    fn face(x: f32, y: f32, h: f32) -> Option<Rect> { Some([x / 1920.0, y / 1080.0, h * 0.75 / 1920.0, h / 1080.0]) }
    #[test]
    fn the_part_holds_still_and_stays_inside() {
        let mut s = Spot::default(); assert_eq!(s.part(HD), None); s.see(face(800.0, 300.0, 270.0), HD); let (n, first) = s.part(HD).unwrap(); assert_eq!((n, first[2], first[3]), (1, 384.0, 512.0));
        // The finder wobbles by a few pixels; the part does not.
        for i in 0..40 { let d = (i % 3) as f32 * 3.0; s.see(face(800.0 + d, 300.0 - d, 270.0 + d), HD); assert_eq!(s.part(HD).unwrap().1, first); } assert_eq!(s.weight, 1.0);
        for (x, y, h) in [(0.0, 0.0, 300.0), (1700.0, 900.0, 300.0), (400.0, -100.0, 1000.0)] { let mut s = Spot::default(); s.see(face(x, y, h), HD); let r = s.part(HD).unwrap().1; assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= 1920.0 && r[1] + r[3] <= 1080.0, "{r:?}"); }
        for small in [(640, 480), (640, 360), (320, 240), (480, 640)] { let mut s = Spot::default(); s.see(face(800.0, 300.0, 270.0), small); let r = s.part(small).unwrap().1; assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= small.0 as f32 && r[1] + r[3] <= small.1 as f32, "{small:?} {r:?}"); }
    }
    #[test]
    fn it_fades_when_you_leave_and_starts_over_for_someone_else() {
        let mut s = Spot::default(); for _ in 0..10 { s.see(face(300.0, 300.0, 270.0), HD); s.part(HD); } for _ in 0..7 { s.see(None, HD); } assert!(!s.seen()); let mut n = 0; while s.part(HD).is_some() { n += 1; assert!(n < 20); } assert!(n > 3, "it must not vanish at once");
        for _ in 0..10 { s.see(face(300.0, 300.0, 270.0), HD); s.part(HD); } s.see(face(1300.0, 300.0, 300.0), HD); assert_eq!(s.weight, 0.0); assert!(s.part(HD).unwrap().1[0] > 1000.0);
    }
    #[test]
    fn a_slow_card_gets_less_and_a_free_one_gets_it_back() {
        let mut s = Spot::default(); for _ in 0..50 { s.time_at(17.0, 36.0, 33.0, 2.0); } assert!(s.allowed < SIZES.len()); while s.allowed > 0 { s.time_at(9.0, 36.0, 33.0, 2.0); } for _ in 0..50 { s.time_at(0.0, 36.0, 33.0, 2.0); } assert_eq!(s.allowed, 0);
        for _ in 0..200 { s.time_at(4.0, 14.0, 33.0, 100.0); } assert_eq!(s.allowed, SIZES.len());
        // Close to the limit it stays where it is instead of going back and forth.
        let mut s = Spot { allowed: 2, ..Spot::default() }; for _ in 0..200 { s.time_at(10.0, 27.0, 33.0, 100.0); } assert_eq!(s.allowed, 2);
    }
}
