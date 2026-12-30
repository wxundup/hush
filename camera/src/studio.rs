//! One camera's picture from start to finish: clean it, find the person, apply the look.
use crate::{brain::Brain, gpu::{Gpu, Input, Path}, look::Look, seer::Seer};
use anyhow::Result;
use std::{sync::Arc, time::Instant};

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Times { pub clean: f32, pub see: f32, pub total: f32 }

pub struct Studio { pub path: Path, pub brain: Brain, person: Vec<u8>, depth: Vec<u8>, have: (bool, bool), n: u64, pub times: Times, /// Milliseconds until the next picture.
    pub budget: f32, thin: u64, load: f32 }
impl Studio {
    pub fn new(g: Arc<Gpu>, input: Input, src: (u32, u32), out: (u32, u32)) -> Self { Self { path: Path::new(g, input, src, out), brain: Brain::default(), person: vec![], depth: vec![], have: (false, false), n: 0, times: Times::default(), budget: 33.0, thin: 1, load: 0.0 } }
    /// Whether there is a last picture to build an in-between one from.
    pub fn ready(&self) -> bool { self.n > 1 }
    pub fn picture(&mut self, bytes: &[u8], look: &Look, seer: Option<&mut Seer>, dt: f32) -> Result<()> {
        let t = Instant::now(); let (src, out) = (self.path.src, self.path.out); let find = seer.is_some() && look.needs_person(); let deep = find && look.needs_depth() && seer.as_ref().is_some_and(|s| s.has_depth());
        // On a slow graphics card the outline is redrawn less often, so the picture itself stays smooth.
        self.load += (self.times.total / self.budget - self.load) * 0.05; if self.n % 30 == 29 { if self.load > 0.85 { self.thin = (self.thin + 1).min(4); } else if self.load < 0.45 { self.thin = (self.thin - 1).max(1); } }
        let see = find && (self.n % self.thin == 0 || !self.have.0);
        // The room hardly moves, so its depth is worked out every fourth picture.
        let now_deep = deep && (self.n % (4 * self.thin) == 0 || !self.have.1);
        let p = self.brain.params(look, out, src, self.have.0 && find, None); let r = self.path.begin(bytes, &p, see, now_deep)?; self.times.clean = t.elapsed().as_secs_f32() * 1000.0;
        let mut near = None; let s = Instant::now();
        if let Some(seer) = seer { 
            if let Some(x) = &r.person { seer.person(x, &mut self.person)?; self.path.set_person(&self.person); self.have.0 = true; } 
            if let Some(x) = &r.depth { seer.depth(x, &mut self.depth)?; self.path.set_depth(&self.depth); self.have.1 = true; }
            if deep && self.have.1 { near = Some(seer.near); }
            self.brain.see(&r.stats, (find && self.have.0).then(|| seer.mask()), look, dt, src.0 as f32 / src.1 as f32);
        } else { self.brain.see(&r.stats, None, look, dt, src.0 as f32 / src.1 as f32); }
        self.times.see = s.elapsed().as_secs_f32() * 1000.0;
        let p = self.brain.params(look, out, src, find && self.have.0, near); self.path.finish(&p); self.n += 1; self.times.total = t.elapsed().as_secs_f32() * 1000.0; Ok(())
    }
}
