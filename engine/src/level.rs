//! Everything that decides how loud you are.
use crate::{dsp::*, settings::*};

/// Turns down what is left between words, and voices much quieter than yours.
pub struct Gate { g: f32, hold: f32, near: f32, open: bool, pub db: f32 }
impl Gate {
    pub fn new() -> Self { Self { g: 0.0, hold: 0.0, near: -40.0, open: false, db: 0.0 } }
    pub fn run(&mut self, x: &mut Hop, vad: f32, clean: bool, s: &Focus, strength: f32) {
        let depth = if s.on { 60.0 * (s.amount * strength).powf(1.3) } else { 0.0 };
        let level = pow_db(power(x));
        if vad > 0.6 && level > -65.0 {
            // Follow the main talker: up at once, down slowly, so a distant voice never becomes the reference
            // quickly, but you can still walk away from the mic.
            self.near = if level > self.near { self.near + (level - self.near) * 0.3 } else { self.near - 0.06 };
        }
        // After noise removal, sudden energy is speech even before the detector is sure. Without it, trust only the detector.
        let onset = clean && level > self.near - 14.0;
        let close = level > self.near - s.reject;
        if (vad > 0.35 && close) || onset { self.open = true; self.hold = s.hold; }
        else if self.hold > 0.0 { self.hold -= 10.0; } else { self.open = false; }
        let to = if self.open { 0.0 } else { -depth };
        let k = tc(if to > self.g { s.attack } else { s.release });
        for v in x.iter_mut() { self.g = to + (self.g - to) * k; if self.g < -0.01 { *v *= lin(self.g); } }
        self.db = self.g;
    }
}

/// Rides the volume like an engineer: slow moves for distance, an instant catch for shouting.
#[derive(Clone)]
pub struct AutoGainer { k: KWeight, avg: f32, seen: f32, gain: f32, used: f32, env: f32, pub level: f32, pub gain_db: f32, pub shout_db: f32 }
impl AutoGainer {
    pub fn new() -> Self { Self { k: KWeight::default(), avg: 0.0, seen: 0.0, gain: 0.0, used: 0.0, env: 0.0, level: -60.0, gain_db: 0.0, shout_db: 0.0 } }
    pub fn preset_gain(&mut self, g: f32) { self.gain = g; }
    pub fn run(&mut self, x: &mut Hop, vad: f32, s: &AutoGain) {
        let p = self.k.power(x);
        let speech = vad > 0.55 && pow_db(p) > -75.0;
        if speech {
            // Louder speech is believed immediately, quieter speech after about a third of a second.
            let k = if p > self.avg { 0.25 } else { 0.03 };
            self.avg += (p - self.avg) * k; self.seen += 1.0;
            self.level = pow_db(self.avg);
            let want = if s.on { (s.target - self.level).clamp(-s.max_cut, s.max_boost) } else { 0.0 };
            let err = want - self.gain;
            // Leave normal ups and downs of speech alone.
            if err.abs() > 1.5 || !s.on {
                // The first second settles fast so you do not start a call too quiet.
                let rush = if self.seen < 100.0 { 4.0 } else { 1.0 };
                self.gain += err.clamp(-s.down_speed * 0.01 * rush, s.up_speed * 0.01 * rush);
            }
        }
        if !s.on { self.gain *= 0.9; if self.gain.abs() < 0.05 { self.gain = 0.0; } }
        self.gain = self.gain.clamp(-s.max_cut, s.max_boost);
        let from = self.used; self.used = self.gain;
        let (up, down) = (tc(1.0), tc(160.0));
        let limit = s.target + s.shout_margin;
        let mut worst = 0f32;
        for (i, v) in x.iter_mut().enumerate() {
            *v *= lin(from + (self.used - from) * (i + 1) as f32 / HOP as f32);
            let a = v.abs();
            self.env = a + (self.env - a) * if a > self.env { up } else { down };
            if s.on && s.shout {
                let over = db(self.env) - limit;
                if over > 0.0 { let cut = over * 0.85; worst = worst.max(cut); *v *= lin(-cut); }
            }
        }
        self.gain_db = self.used; self.shout_db = -worst;
    }
}

pub struct Comp { env: f32, mix: Glide, pub db: f32 }
impl Comp {
    pub fn new() -> Self { Self { env: -90.0, mix: Glide::new(0.0), db: 0.0 } }
    pub fn run(&mut self, x: &mut Hop, s: &Compressor, strength: f32) {
        self.mix.step(if s.on { s.amount * strength } else { 0.0 });
        if self.mix.idle() { self.db = 0.0; return; }
        let (at, rl) = (tc(s.attack), tc(s.release));
        let mut worst = 0f32;
        for (i, v) in x.iter_mut().enumerate() {
            let l = db(v.abs());
            // Smooth the wanted reduction, not the waveform, so low voices do not distort.
            let o = l - s.threshold;
            let r = 1.0 - 1.0 / s.ratio;
            let cut = if 2.0 * o < -s.knee { 0.0 } else if 2.0 * o.abs() <= s.knee && s.knee > 0.0 { r * (o + s.knee / 2.0).powi(2) / (2.0 * s.knee) } else { r * o };
            if self.env < 0.0 { self.env = 0.0; }
            self.env = cut + (self.env - cut) * if cut > self.env { at } else { rl };
            worst = worst.max(self.env);
            let m = self.mix.at(i);
            *v *= 1.0 - m + m * lin(s.makeup - self.env);
        }
        self.db = -worst;
    }
}

/// Slow correction towards one loudness, measured the way broadcasters do.
#[derive(Clone)]
pub struct Leveler { k: KWeight, out: KWeight, avg: f32, n: f32, gain: f32, used: f32, blocks: std::collections::VecDeque<f32>, pub lufs: f32, pub gain_db: f32 }
impl Leveler {
    pub fn new() -> Self { Self { k: KWeight::default(), out: KWeight::default(), avg: 0.0, n: 0.0, gain: 0.0, used: 0.0, blocks: Default::default(), lufs: -70.0, gain_db: 0.0 } }
    pub fn run(&mut self, x: &mut Hop, vad: f32, s: &Loudness) {
        let p = self.k.power(x);
        if vad > 0.5 && p > 1e-6 {
            self.n = (self.n + 1.0).min(s.window * 100.0);
            self.avg += (p - self.avg) / self.n;
            if self.n > 40.0 {
                let want = if s.on { (s.target - (pow_db(self.avg) - 0.691)).clamp(-s.range, s.range) } else { 0.0 };
                self.gain += (want - self.gain).clamp(-0.04, 0.04);
            }
        }
        if !s.on { self.gain *= 0.95; if self.gain.abs() < 0.02 { self.gain = 0.0; } }
        self.gain = self.gain.clamp(-s.range, s.range);
        let from = self.used; self.used = self.gain;
        if from != 0.0 || self.used != 0.0 { for (i, v) in x.iter_mut().enumerate() { *v *= lin(from + (self.used - from) * (i + 1) as f32 / HOP as f32); } }
        self.gain_db = self.used;
    }
    /// Short-term loudness of what other people hear, over the last three seconds.
    pub fn measure(&mut self, x: &Hop) {
        self.blocks.push_back(self.out.power(x));
        if self.blocks.len() > 300 { self.blocks.pop_front(); }
        self.lufs = (pow_db(self.blocks.iter().sum::<f32>() / self.blocks.len() as f32) - 0.691).max(-70.0);
    }
}

/// Look-ahead limiter: sees peaks 2 ms early, so the ceiling holds without crackle.
pub struct PeakLimiter { delay: Delay, ring: Vec<f32>, pos: usize, env: f32, avg: Vec<f32>, sum: f64, pub db: f32 }
impl PeakLimiter {
    pub const DELAY: usize = 96;
    pub fn new() -> Self { let n = Self::DELAY; Self { delay: Delay::new(n), ring: vec![1.0; n + 1], pos: 0, env: 1.0, avg: vec![1.0; n], sum: n as f64, db: 0.0 } }
    pub fn run(&mut self, x: &mut Hop, boost: &mut Glide, s: &Limiter) {
        let c = lin(s.ceiling); let rel = tc(s.release);
        let mut worst = 1f32;
        for (i, v) in x.iter_mut().enumerate() {
            let y = *v * lin(boost.at(i));
            let n = self.ring.len();
            self.ring[self.pos % n] = if y.abs() > c { c / y.abs() } else { 1.0 };
            let need = self.ring.iter().fold(1f32, |a, &b| a.min(b));
            self.env = if need < self.env { need } else { need + (self.env - need) * rel };
            // Averaging the held minimum over the look-ahead turns the step into a ramp that still arrives in time.
            let m = self.avg.len(); let k = self.pos % m;
            self.sum += (self.env - self.avg[k]) as f64; self.avg[k] = self.env;
            self.pos += 1;
            let g = (self.sum / m as f64) as f32;
            worst = worst.min(g);
            *v = (self.delay.run(y) * g).clamp(-c, c);
        }
        if self.pos % (HOP * 1000) == 0 { self.sum = self.avg.iter().map(|&v| v as f64).sum(); }
        self.db = db(worst);
    }
}
