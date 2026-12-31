//! One camera's picture from start to finish: clean it, find the person, apply the look.
use crate::{brain::Brain, face::{Doing, Face, Half, SIZES}, gpu::{Gpu, Input, Path}, look::Look, seer::Seer};
use anyhow::Result;
use std::{sync::Arc, time::Instant};

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Times { pub clean: f32, pub see: f32, pub face: f32, pub total: f32 }

pub struct Studio { pub path: Path, pub brain: Brain, person: Vec<u8>, depth: Vec<u8>, cut: Vec<Half>, drawn: Vec<Half>, have: (bool, bool), n: u64, drew: u64, pub times: Times, /// Milliseconds until the next picture.
    pub budget: f32, /// And how many of them go to handing the picture on.
    pub after: f32, pub face: Doing, thin: u64, load: f32 }
impl Studio {
    pub fn new(g: Arc<Gpu>, input: Input, src: (u32, u32), out: (u32, u32)) -> Self { Self { path: Path::new(g, input, src, out), brain: Brain::default(), person: vec![], depth: vec![], cut: vec![], drawn: vec![], have: (false, false), n: 0, drew: u64::MAX, times: Times::default(), budget: 33.0, after: 0.0, face: Doing::Off, thin: 1, load: 0.0 } }
    /// Whether there is a last picture to build an in-between one from.
    pub fn ready(&self) -> bool { self.n > 1 }
    /// Whether the face gets drawn again: only for 4K, and only when the camera itself has less than that to give.
    pub fn wants_face(look: &Look, src: (u32, u32), out: (u32, u32)) -> bool { look.face.on && look.strength > 0.0 && out.1 > 1440 && src.0.min(src.1) >= 240 && (out.0 as f32 / src.0 as f32).max(out.1 as f32 / src.1 as f32) > 1.3 }
    pub fn picture(&mut self, bytes: &[u8], look: &Look, seer: Option<&mut Seer>, face: Option<&mut Face>, dt: f32) -> Result<()> {
        let t = Instant::now(); let (src, out) = (self.path.src, self.path.out); let find = seer.is_some() && look.needs_person(); let deep = find && look.needs_depth() && seer.as_ref().is_some_and(|s| s.has_depth());
        // On a slow graphics card the outline is redrawn less often, so the picture itself stays smooth.
        self.load += (self.times.total / self.budget - self.load) * 0.05; if self.n % 30 == 29 { if self.load > 0.85 { self.thin = (self.thin + 1).min(4); } else if self.load < 0.45 { self.thin = (self.thin - 1).max(1); } }
        let mut face = face.filter(|_| Self::wants_face(look, src, out)); let seek = face.as_ref().is_some_and(|f| f.spot.allowed > 0 && self.n % if f.spot.seen() { 2 } else { 6 } == 0);
        // The outline and the face are worked out for every second picture, one after the other, and follow the motion in between. A slow camera moves too far for that.
        let each = if self.budget < 45.0 { 2 } else { 1 }; let see = find && (self.n % (each * self.thin) == 0 || !self.have.0);
        // The room hardly moves, so its depth is worked out every fourth picture.
        let now_deep = deep && (self.n % (4 * self.thin) == 0 || !self.have.1);
        let p = self.brain.params(look, out, src, self.have.0 && find, None); let r = self.path.begin(bytes, &p, see || seek, now_deep)?; self.times.clean = t.elapsed().as_secs_f32() * 1000.0;
        let begun = Instant::now(); self.times.face = 0.0; self.face = Doing::Off; let mut part = None; let mut draw = None; let mut kept = false; if find && !see { self.path.keep_person(); }
        if let Some(f) = &mut face {
            if seek && let Some(x) = &r.person { match f.find(x) { Ok(at) => f.spot.see(at, src), Err(e) => { log::warn!("face finder: {e}"); self.face = Doing::Failed; } } }
            if let Some((size, at)) = f.spot.part(src) {
                // A face very close to the camera gets shrunk for the model, and what that loses has to come from the normal picture.
                let shrunk = at[3] / SIZES[size].1 as f32; let weight = look.strength * f.spot.weight * (1.0 - 0.4 * (shrunk - 1.0)).clamp(0.4, 1.0);
                if each == 2 && self.n % 2 == 0 { kept = self.drew == self.n.wrapping_sub(1); if kept { self.path.keep_face(weight); } }
                else { let cut = &mut self.cut; self.path.crop(at, SIZES[size], |v| { cut.clear(); cut.extend_from_slice(v); })?; part = Some((size, at, weight)); draw = Some(&mut **f); }
            }
        }
        let (cut, drawn) = (&self.cut, &mut self.drawn); let mut near = None;
        // Finding the person and drawing the face wait for the graphics card most of the time, so they do it together.
        let face_time = std::thread::scope(|scope| -> Result<Option<Result<f32>>> {
            let job = draw.zip(part).map(|(f, (size, ..))| scope.spawn(move || { crate::hurry(); f.draw(size, cut, drawn)?; Ok::<_, anyhow::Error>(begun.elapsed().as_secs_f32() * 1000.0) })); let s = Instant::now();
            if let Some(seer) = seer {
                if see && let Some(x) = &r.person { seer.person(x, &mut self.person)?; self.path.set_person(&self.person); self.have.0 = true; }
                if let Some(x) = &r.depth { seer.depth(x, &mut self.depth)?; self.path.set_depth(&self.depth); self.have.1 = true; }
                if deep && self.have.1 { near = Some(seer.near); }
                self.brain.see(&r.stats, (find && self.have.0).then(|| seer.mask()), look, dt, src.0 as f32 / src.1 as f32);
            } else { self.brain.see(&r.stats, None, look, dt, src.0 as f32 / src.1 as f32); }
            self.times.see = s.elapsed().as_secs_f32() * 1000.0; Ok(job.map(|j| j.join().unwrap_or_else(|_| Err(anyhow::anyhow!("stopped")))))
        })?;
        // The rest of the picture is fine without it.
        match (face_time, part) { (Some(Ok(t)), Some((size, at, weight))) => { self.path.set_face(at, SIZES[size], &self.drawn, weight); self.times.face = t; self.drew = self.n; } (Some(Err(e)), _) => { log::warn!("face model: {e}"); self.face = Doing::Failed; } _ => {} }
        if self.face != Doing::Failed && let Some(f) = &face { self.face = if f.spot.allowed == 0 { Doing::Busy } else if f.spot.seen() { Doing::On } else { Doing::Nobody }; }
        let p = self.brain.params(look, out, src, find && self.have.0, near); self.path.finish(&p); self.n += 1; self.times.total = t.elapsed().as_secs_f32() * 1000.0;
        // The pictures that only reuse the face say nothing about the time it takes.
        if !kept && let Some(f) = &mut face { f.spot.time(self.times.face, self.times.total + self.after, self.budget); } Ok(())
    }
}
