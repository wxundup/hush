//! Fixes that belong right after the microphone: clipped peaks, rumble, mains hum.
use crate::{dsp::*, settings::*};

/// Rebuilds the tops of clipped peaks. A run of samples pinned at the same level is
/// replaced by a cubic that keeps the slope on both sides, so a flat top becomes round again.
pub struct Declip { buf: Vec<f32>, pub ceiling: f32, pub repaired: f32 }
impl Declip {
    pub const DELAY: usize = 96;
    pub fn new() -> Self { Self { buf: vec![0.0; Self::DELAY + HOP], ceiling: 1.0, repaired: 0.0 } }
    pub fn run(&mut self, x: &mut Hop, s: &Clip) {
        self.buf.copy_within(HOP.., 0);
        self.buf[Self::DELAY..].copy_from_slice(x);
        self.repaired = 0.0;
        // Clipping pins several consecutive samples to the loudest value in the hop.
        let top = peak(&self.buf);
        let floor = 0.97 - 0.75 * s.sensitivity;
        if s.on && top > floor {
            let t = top * 0.992;
            let mut i = 2;
            while i < HOP + Self::DELAY - 2 {
                if self.buf[i].abs() < t { i += 1; continue; }
                let (a, sign) = (i, self.buf[i].signum());
                while i < self.buf.len() && self.buf[i] * sign >= t { i += 1; }
                let n = i - a;
                // A run that reaches the end is still arriving; it is handled next hop.
                if n < 3 || n > 80 || i + 1 >= self.buf.len() { continue; }
                let (p0, p1) = (self.buf[a - 1], self.buf[i]);
                let (m0, m1) = ((self.buf[a - 1] - self.buf[a - 2]) * (n + 1) as f32, (self.buf[i + 1] - self.buf[i]) * (n + 1) as f32);
                for k in 0..n {
                    let u = (k + 1) as f32 / (n + 1) as f32; let (u2, u3) = (u * u, u * u * u);
                    let y = (2.0 * u3 - 3.0 * u2 + 1.0) * p0 + (u3 - 2.0 * u2 + u) * m0 + (3.0 * u2 - 2.0 * u3) * p1 + (u3 - u2) * m1;
                    let y = sign * (y * sign).clamp(top, top * 3.0);
                    self.repaired = self.repaired.max(db(y.abs() / top));
                    self.buf[a + k] = y;
                }
            }
        }
        x.copy_from_slice(&self.buf[..HOP]);
    }
}

pub struct RumbleFilter { f: [Biquad; 4], mix: Glide, freq: f32, slope: f32 }
impl RumbleFilter {
    pub fn new() -> Self { Self { f: Default::default(), mix: Glide::new(0.0), freq: 0.0, slope: 0.0 } }
    pub fn run(&mut self, x: &mut Hop, s: &Rumble) {
        self.mix.step(s.on as u8 as f32);
        if self.mix.idle() { return; }
        let n = (s.slope / 12.0).round().clamp(1.0, 4.0) as usize;
        if (self.freq, self.slope) != (s.freq, s.slope) {
            (self.freq, self.slope) = (s.freq, s.slope);
            // Butterworth section Qs, so any slope stays flat above the corner.
            for i in 0..n {
                let q = 1.0 / (2.0 * ((2 * i + 1) as f32 * std::f32::consts::PI / (4 * n) as f32).cos());
                self.f[i].c = Coef::highpass(s.freq, q);
            }
        }
        for (i, v) in x.iter_mut().enumerate() {
            let y = self.f[..n].iter_mut().fold(*v, |a, f| f.run(a));
            *v += (y - *v) * self.mix.at(i);
        }
    }
}

/// Finds 50 or 60 Hz hum by its fixed spectral lines, then cuts it and its harmonics.
pub struct HumFilter { cut: [Biquad; 12], depth: Glide, ring: Vec<f32>, win: Vec<f32>, pos: usize, tick: usize, e50: f32, streak: i32, base: f32, set: (f32, f32), pub found: f32, pub excess: f32 }
impl HumFilter {
    const N: usize = 12_000; // 1 s at 12 kHz
    pub fn new() -> Self {
        let win = (0..Self::N).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / Self::N as f32).cos()).collect();
        Self { cut: Default::default(), depth: Glide::new(0.0), ring: vec![0.0; Self::N], win, pos: 0, tick: 0, e50: 0.0, streak: 0, base: 60.0, set: (0.0, 0.0), found: 0.0, excess: 0.0 }
    }
    fn tone(&self, f: f32) -> f32 {
        let c = 2.0 * (2.0 * std::f64::consts::PI * f as f64 / 12_000.0).cos();
        let (mut a, mut b) = (0f64, 0f64);
        let (tail, head) = self.ring.split_at(self.pos);
        for (v, w) in head.iter().chain(tail).zip(&self.win) { let s = (v * w) as f64 + c * a - b; b = a; a = s; }
        pow_db((a * a + b * b - c * a * b) as f32)
    }
    fn excess_at(&self, base: f32) -> f32 {
        // Hum is a line: compare each harmonic with the spectrum a few hertz to either side.
        [1.0, 2.0, 3.0, 5.0].iter().map(|h| { let f = base * h; (self.tone(f) - 0.5 * (self.tone(f - 7.0) + self.tone(f + 7.0))).clamp(0.0, 25.0) }).sum::<f32>() / 4.0
    }
    pub fn run(&mut self, x: &mut Hop, s: &Hum, strength: f32) {
        for q in x.chunks_exact(4) { self.ring[self.pos] = q.iter().sum::<f32>() * 0.25; self.pos = (self.pos + 1) % Self::N; }
        self.tick += 1;
        if self.tick % 100 == 50 { self.e50 = self.excess_at(50.0); }
        if self.tick % 100 == 0 {
            let e60 = self.excess_at(60.0);
            let (f, e) = if e60 >= self.e50 { (60.0, e60) } else { (50.0, self.e50) };
            // A sung note can look like hum for a second. Real hum keeps showing up.
            self.streak = (self.streak + if e > 7.0 { 1 } else { -1 }).clamp(0, 6);
            self.excess = e;
            if self.streak >= 2 { self.found = f; } else if self.streak == 0 { self.found = 0.0; }
        }
        let base = match s.mains { Mains::Hz50 => 50.0, Mains::Hz60 => 60.0, Mains::Auto if self.found > 0.0 => self.found, _ => self.base };
        let want = s.on && (s.mains != Mains::Auto || self.found > 0.0);
        self.depth.step(if want { s.amount * strength } else { 0.0 });
        if self.depth.idle() { self.base = base; return; }
        if (base, self.depth.v) != self.set {
            self.set = (base, self.depth.v); self.base = base;
            for (h, f) in self.cut.iter_mut().enumerate() { let (fr, g) = (base * (h + 1) as f32, -36.0 * self.depth.v / (1.0 + h as f32 * 0.12)); f.c = Coef::peaking(fr, fr / 3.0 * lin(-g / 2.0), g); }
        }
        let n = s.harmonics.round() as usize;
        for v in x.iter_mut() { *v = self.cut[..n].iter_mut().fold(*v, |a, f| f.run(a)); }
    }
}
