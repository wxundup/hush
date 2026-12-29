//! Small building blocks shared by the processors.
use std::f32::consts::PI;

pub const SR: f32 = 48_000.0;
/// Everything runs in 10 ms hops.
pub const HOP: usize = 480;
pub type Hop = [f32; HOP];

pub fn db(x: f32) -> f32 { 20.0 * x.max(1e-9).log10() }
pub fn pow_db(x: f32) -> f32 { 10.0 * x.max(1e-18).log10() }
pub fn lin(d: f32) -> f32 { 10f32.powf(d / 20.0) }
/// One-pole coefficient for a time constant in milliseconds, per sample.
pub fn tc(ms: f32) -> f32 { (-1.0 / (ms * 0.001 * SR)).exp() }
/// Same, per hop.
pub fn tc_hop(ms: f32) -> f32 { (-(HOP as f32) / (ms * 0.001 * SR)).exp() }
pub fn power(x: &[f32]) -> f32 { x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32 }
pub fn peak(x: &[f32]) -> f32 { x.iter().fold(0.0, |a, v| a.max(v.abs())) }

/// A value that glides to its target instead of jumping, so sliders never click.
#[derive(Clone, Copy)]
pub struct Glide { pub v: f32, last: f32 }
impl Glide {
    pub fn new(v: f32) -> Self { Self { v, last: v } }
    /// Advance one hop; `at(i)` then interpolates across it.
    pub fn step(&mut self, target: f32) {
        self.last = self.v;
        self.v += (target - self.v) * 0.3;
        if (self.v - target).abs() < 1e-4 { self.v = target; }
    }
    pub fn at(&self, i: usize) -> f32 { self.last + (self.v - self.last) * (i + 1) as f32 / HOP as f32 }
    pub fn idle(&self) -> bool { self.v == 0.0 && self.last == 0.0 }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Coef { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32 }
impl Coef {
    fn norm(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
    }
    fn wa(f: f32, q: f32) -> (f32, f32) { let w = 2.0 * PI * f.min(SR * 0.47) / SR; (w.cos(), w.sin() / (2.0 * q)) }
    pub fn highpass(f: f32, q: f32) -> Self { let (c, a) = Self::wa(f, q); Self::norm((1.0 + c) / 2.0, -1.0 - c, (1.0 + c) / 2.0, 1.0 + a, -2.0 * c, 1.0 - a) }
    pub fn lowpass(f: f32, q: f32) -> Self { let (c, a) = Self::wa(f, q); Self::norm((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + a, -2.0 * c, 1.0 - a) }
    pub fn peaking(f: f32, q: f32, gain: f32) -> Self {
        let (c, a) = Self::wa(f, q); let g = 10f32.powf(gain / 40.0);
        Self::norm(1.0 + a * g, -2.0 * c, 1.0 - a * g, 1.0 + a / g, -2.0 * c, 1.0 - a / g)
    }
    pub fn shelf(f: f32, gain: f32, high: bool) -> Self {
        let (c, al) = Self::wa(f, 0.707); let a = 10f32.powf(gain / 40.0); let s = 2.0 * a.sqrt() * al;
        let c = if high { -c } else { c };
        let k = if high { -1.0 } else { 1.0 };
        Self::norm(a * ((a + 1.0) - (a - 1.0) * c + s), k * 2.0 * a * ((a - 1.0) - (a + 1.0) * c), a * ((a + 1.0) - (a - 1.0) * c - s),
            (a + 1.0) + (a - 1.0) * c + s, k * -2.0 * ((a - 1.0) + (a + 1.0) * c), (a + 1.0) + (a - 1.0) * c - s)
    }
    /// Magnitude in dB, used by tests and the EQ curve.
    pub fn response(&self, f: f32) -> f32 {
        let w = 2.0 * PI * f / SR; let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let n = (self.b0 + self.b1 * c1 + self.b2 * c2).powi(2) + (self.b1 * s1 + self.b2 * s2).powi(2);
        let d = (1.0 + self.a1 * c1 + self.a2 * c2).powi(2) + (self.a1 * s1 + self.a2 * s2).powi(2);
        pow_db(n / d)
    }
}

#[derive(Clone, Copy, Default)]
pub struct Biquad { pub c: Coef, z1: f64, z2: f64 }
impl Biquad {
    pub fn new(c: Coef) -> Self { Self { c, z1: 0.0, z2: 0.0 } }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let x = x as f64;
        let y = self.c.b0 as f64 * x + self.z1;
        self.z1 = self.c.b1 as f64 * x - self.c.a1 as f64 * y + self.z2;
        self.z2 = self.c.b2 as f64 * x - self.c.a2 as f64 * y;
        y as f32
    }
}

/// BS.1770 loudness weighting at 48 kHz.
#[derive(Clone)]
pub struct KWeight(Biquad, Biquad);
impl Default for KWeight {
    fn default() -> Self {
        Self(
            Biquad::new(Coef { b0: 1.535_124_9, b1: -2.691_696_2, b2: 1.198_392_8, a1: -1.690_659_3, a2: 0.732_480_8 }),
            Biquad::new(Coef { b0: 1.0, b1: -2.0, b2: 1.0, a1: -1.990_047_5, a2: 0.990_072_25 }),
        )
    }
}
impl KWeight {
    pub fn power(&mut self, x: &[f32]) -> f32 {
        x.iter().map(|&v| { let y = self.1.run(self.0.run(v)); y * y }).sum::<f32>() / x.len() as f32
    }
}

pub struct Delay { buf: Vec<f32>, pos: usize }
impl Delay {
    pub fn new(n: usize) -> Self { Self { buf: vec![0.0; n], pos: 0 } }
    pub fn len(&self) -> usize { self.buf.len() }
    pub fn is_empty(&self) -> bool { self.buf.is_empty() }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        if self.buf.is_empty() { return x; }
        let y = std::mem::replace(&mut self.buf[self.pos], x);
        self.pos = (self.pos + 1) % self.buf.len();
        y
    }
}
