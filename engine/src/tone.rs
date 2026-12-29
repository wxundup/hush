//! Everything that changes the color of the voice.
use crate::{dsp::*, settings::*};
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex32};
use std::sync::Arc;

pub const BANDS: usize = 11;
pub const CENTERS: [f32; BANDS] = [100.0, 160.0, 250.0, 400.0, 630.0, 1000.0, 1600.0, 2500.0, 4000.0, 6300.0, 10000.0];
/// Average speech spectrum across talkers and languages (Byrne et al., 1994), summed to these bands.
const SPEECH: [f32; BANDS] = [58.5, 61.5, 63.5, 65.5, 63.0, 57.5, 54.0, 50.5, 47.5, 46.0, 45.0];
fn voicing(v: Voicing) -> [f32; BANDS] {
    match v {
        Voicing::Natural => [0.0; BANDS],
        Voicing::Broadcast => [2.5, 2.5, 0.5, -2.0, -1.5, 0.0, 1.0, 2.5, 3.5, 3.0, 3.5],
        Voicing::Clear => [-5.0, -3.0, -2.0, -1.5, 0.0, 1.0, 2.5, 4.0, 4.0, 2.5, 1.0],
        Voicing::Warm => [3.0, 3.5, 2.5, 1.0, 0.0, 0.0, 0.0, -0.5, -1.0, -1.5, -2.0],
    }
}

pub struct Analyzer { fft: Arc<dyn RealToComplex<f32>>, win: Vec<f32>, buf: Vec<f32>, tmp: Vec<f32>, spec: Vec<Complex32>, scratch: Vec<Complex32>, pub pow: Vec<f32> }
impl Analyzer {
    pub const N: usize = 2048;
    pub fn new() -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(Self::N);
        Self { win: (0..Self::N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / Self::N as f32).cos()).collect(), buf: vec![0.0; Self::N], tmp: vec![0.0; Self::N],
            spec: fft.make_output_vec(), scratch: fft.make_scratch_vec(), pow: vec![0.0; Self::N / 2 + 1], fft }
    }
    pub fn push(&mut self, x: &Hop) { self.buf.copy_within(HOP.., 0); let n = Self::N - HOP; self.buf[n..].copy_from_slice(x); }
    pub fn update(&mut self) {
        for ((t, b), w) in self.tmp.iter_mut().zip(&self.buf).zip(&self.win) { *t = b * w; }
        let _ = self.fft.process_with_scratch(&mut self.tmp, &mut self.spec, &mut self.scratch);
        // Scaled so a full-scale sine reads 0 dB in its bin.
        for (p, c) in self.pow.iter_mut().zip(&self.spec) { *p = c.norm_sqr() * (4.0 / Self::N as f32).powi(2); }
    }
    pub fn band(&self, lo: f32, hi: f32) -> f32 {
        let hz = SR / Self::N as f32;
        let (a, b) = ((lo / hz).round().max(1.0) as usize, ((hi / hz).round() as usize).min(Self::N / 2));
        self.pow[a..=b.max(a)].iter().sum()
    }
}

/// Learns what your voice sounds like through this mic, then bends it towards a studio curve.
pub struct ToneMatch { an: Analyzer, pub avg: [f32; BANDS], pub n: f32, f: [Biquad; BANDS], pub curve: [f32; BANDS], tick: u32 }
impl ToneMatch {
    pub fn new() -> Self { Self { an: Analyzer::new(), avg: [0.0; BANDS], n: 0.0, f: Default::default(), curve: [0.0; BANDS], tick: 0 } }
    /// Continue from an earlier session, but stay easy to convince in case the mic moved.
    pub fn restore(&mut self, avg: [f32; BANDS]) { if avg.iter().all(|v| v.is_finite() && *v >= 0.0) && avg[4] > 0.0 { self.avg = avg; self.n = 150.0; } }
    pub fn forget(&mut self) { self.avg = [0.0; BANDS]; self.n = 0.0; }
    pub fn run(&mut self, x: &mut Hop, vad: f32, s: &AutoTone, strength: f32) {
        self.an.push(x);
        self.tick += 1;
        if self.tick % 2 == 0 {
            if vad > 0.7 && pow_db(power(x)) > -55.0 {
                self.an.update();
                self.n = (self.n + 1.0).min(s.speed * 50.0);
                for (b, &f) in CENTERS.iter().enumerate() { let e = self.an.band(f / 1.26, f * 1.26); self.avg[b] += (e - self.avg[b]) / self.n; }
            }
            self.solve(s, strength);
        }
        if self.curve.iter().all(|g| g.abs() < 0.02) { return; }
        for v in x.iter_mut() { *v = self.f.iter_mut().fold(*v, |a, f| f.run(a)); }
    }
    fn solve(&mut self, s: &AutoTone, strength: f32) {
        let mut want = [0.0; BANDS];
        if s.on && self.n > 25.0 {
            let v = voicing(s.voicing);
            for b in 0..BANDS { want[b] = SPEECH[b] + v[b] - pow_db(self.avg[b]); }
            let mid = want[2..9].iter().sum::<f32>() / 7.0;
            let trust = (self.n / 120.0).min(1.0) * s.amount * strength;
            for w in want.iter_mut() { *w = ((*w - mid) * trust).clamp(-s.max_change, s.max_change); }
            // Bands the mic barely captures hold only hiss, so never push them hard.
            for b in 0..BANDS { if pow_db(self.avg[b]) < -78.0 { want[b] = want[b].min(2.0); } }
        }
        for b in 0..BANDS {
            let d = (want[b] - self.curve[b]).clamp(-0.12, 0.12);
            if d != 0.0 { self.curve[b] += d; }
            // Neighbouring bands overlap, so each contributes a little less than its share.
            let c = Coef::peaking(CENTERS[b], 1.7, self.curve[b] * 0.82);
            if c != self.f[b].c { self.f[b].c = c; }
        }
    }
}

pub struct Equalizer { f: [Biquad; 5], g: [Glide; 5], set: Option<Eq> }
impl Equalizer {
    pub fn new() -> Self { Self { f: Default::default(), g: [Glide::new(0.0); 5], set: None } }
    pub fn coefs(s: &Eq, g: [f32; 5]) -> [Coef; 5] {
        [Coef::shelf(s.low_freq, g[0], false), Coef::peaking(s.mud_freq, s.mud_width, g[1]), Coef::peaking(s.mid_freq, s.mid_width, g[2]),
            Coef::peaking(s.presence_freq, s.presence_width, g[3]), Coef::shelf(s.air_freq, g[4], true)]
    }
    pub fn run(&mut self, x: &mut Hop, s: &Eq) {
        let want = [s.low_gain, s.mud_gain, s.mid_gain, s.presence_gain, s.air_gain];
        let before = self.g.map(|g| g.v);
        for (g, w) in self.g.iter_mut().zip(want) { g.step(if s.on { w } else { 0.0 }); }
        let now = self.g.map(|g| g.v);
        if now == [0.0; 5] && before == now { return; }
        if now != before || self.set.as_ref() != Some(s) {
            for (f, c) in self.f.iter_mut().zip(Self::coefs(s, now)) { f.c = c; }
            self.set = Some(s.clone());
        }
        for v in x.iter_mut() { *v = self.f.iter_mut().fold(*v, |a, f| f.run(a)); }
    }
}

/// Gives dull mics back some top end by doubling frequencies the mic did capture.
pub struct Exciter { pre: [Biquad; 2], cap: [Biquad; 2], post: [Biquad; 2], env: f32, mix: Glide, freq: f32 }
impl Exciter {
    pub fn new() -> Self { Self { pre: Default::default(), cap: Default::default(), post: Default::default(), env: 0.0, mix: Glide::new(0.0), freq: 0.0 } }
    pub fn run(&mut self, x: &mut Hop, s: &Detail, strength: f32) {
        self.mix.step(if s.on { s.amount * strength } else { 0.0 });
        if self.mix.idle() { return; }
        if self.freq != s.freq {
            self.freq = s.freq;
            for f in &mut self.pre { f.c = Coef::highpass(s.freq * 0.5, 0.707); }
            for f in &mut self.cap { f.c = Coef::lowpass((s.freq * 1.4).min(10_500.0), 0.707); }
            for f in &mut self.post { f.c = Coef::highpass(s.freq, 0.707); }
        }
        let k = tc(6.0);
        for (i, v) in x.iter_mut().enumerate() {
            let b = self.cap.iter_mut().fold(self.pre.iter_mut().fold(*v, |a, f| f.run(a)), |a, f| f.run(a));
            self.env = (b * b).max(1e-12) + (self.env - b * b) * k;
            // Squaring a band and dividing by its level makes the octave above, at the same loudness.
            let h = self.post.iter_mut().fold(b * b / self.env.sqrt(), |a, f| f.run(a));
            *v += h * self.mix.at(i) * 1.4;
        }
    }
}

/// Dynamic cut of one region, driven by how much that region sticks out of the voice.
/// Used at the top for hissy S sounds and at the bottom for P and B pops.
pub struct BandTamer { split: [Biquad; 2], high: bool, band: f32, full: f32, usual: f32, g: f32, freq: f32, pub db: f32 }
impl BandTamer {
    pub fn new(high: bool) -> Self { Self { split: Default::default(), high, band: 0.0, full: 0.0, usual: 0.0, g: 0.0, freq: 0.0, db: 0.0 } }
    pub fn run(&mut self, x: &mut Hop, on: bool, amount: f32, freq: f32) {
        let a = if on { amount } else { 0.0 };
        if a == 0.0 && self.g > -0.01 { self.db = 0.0; return; }
        if self.freq != freq { self.freq = freq; for f in &mut self.split { f.c = if self.high { Coef::highpass(freq, 0.707) } else { Coef::lowpass(freq, 0.707) }; } }
        let (kb, kf) = (tc(if self.high { 2.0 } else { 6.0 }), tc(120.0));
        let (at, rl) = (tc(if self.high { 0.8 } else { 2.0 }), tc(if self.high { 40.0 } else { 90.0 }));
        // S: allowed ratio against the whole voice. Pop: allowed jump above the usual bass of this voice.
        let allow = if self.high { -4.0 - 14.0 * a } else { 12.0 - 9.0 * a };
        let deepest = if self.high { 18.0 * a } else { 30.0 * a };
        let mut worst = 0f32;
        for v in x.iter_mut() {
            let b = self.split.iter_mut().fold(*v, |s, f| f.run(s));
            self.band = b * b + (self.band - b * b) * kb;
            self.full = *v * *v + (self.full - *v * *v) * kf;
            let over = if self.high { pow_db(self.band) - pow_db(self.full) } else { pow_db(self.band) - pow_db(self.usual.max(1e-7)) } - allow;
            let to = if over > 0.0 { -(over * 0.8).min(deepest) } else { 0.0 };
            self.g = to + (self.g - to) * if to < self.g { at } else { rl };
            worst = worst.min(self.g);
            *v += b * (lin(self.g) - 1.0);
        }
        if !self.high && self.full > 1e-6 { let k = if self.band > self.usual { 0.01 } else { 0.04 }; self.usual += (self.band - self.usual) * k; }
        self.db = worst;
    }
}
