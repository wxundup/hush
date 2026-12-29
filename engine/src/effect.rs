//! Places and devices your voice can sound like it is coming from.
use crate::{dsp::*, settings::*};

pub struct Effects { mix: Glide, kind: Option<Place>, hp: [Biquad; 2], lp: [Biquad; 2], env: f32, seed: u32, turn: f32, comb: Delay, last: f32, hall: Hall }
impl Effects {
    pub fn new() -> Self { Self { mix: Glide::new(0.0), kind: None, hp: Default::default(), lp: Default::default(), env: 0.0, seed: 1, turn: 0.0, comb: Delay::new(384), last: 0.0, hall: Hall::new() } }
    pub fn run(&mut self, x: &mut Hop, s: &Effect) {
        // Fade out before switching to another effect, so the change never clicks.
        let same = self.kind == Some(s.kind);
        self.mix.step(if s.on && same { s.amount } else { 0.0 });
        if self.mix.idle() {
            if !s.on { if self.kind.is_some() { *self = Self::new(); } return; }
            if !same {
                *self = Self { kind: Some(s.kind), ..Self::new() };
                let (lo, hi) = if s.kind == Place::Radio { (550.0, 2600.0) } else { (320.0, 3300.0) };
                self.hp = [Biquad::new(Coef::highpass(lo, 0.707)); 2]; self.lp = [Biquad::new(Coef::lowpass(hi, 0.707)); 2];
            }
            return;
        }
        let k = tc(30.0);
        for (i, v) in x.iter_mut().enumerate() {
            let m = self.mix.at(i); let dry = *v;
            *v = match self.kind {
                Some(p @ (Place::Phone | Place::Radio)) => {
                    let radio = p == Place::Radio;
                    let band = self.hp.iter_mut().chain(&mut self.lp).fold(dry, |a, f| f.run(a));
                    self.env = band.abs() + (self.env - band.abs()) * k;
                    self.seed ^= self.seed << 13; self.seed ^= self.seed >> 17; self.seed ^= self.seed << 5;
                    let hiss = self.seed as f32 / u32::MAX as f32 - 0.5;
                    let drive = if radio { 9.0 } else { 1.8 };
                    let dirty = (band * drive).tanh() / drive.powf(0.72) + if radio { hiss * (0.004 + self.env * 0.12) } else { 0.0 };
                    dry + (dirty * 1.4 - dry) * m
                }
                Some(Place::Robot) => {
                    self.turn = (self.turn + 62.0 / SR).fract();
                    let ring = dry * (std::f32::consts::TAU * self.turn).sin() * 1.3;
                    self.last = self.comb.run(dry * 0.6 + ring * 0.4 + self.last * 0.72);
                    dry + (self.last * 0.75 - dry) * m
                }
                // The voice itself stays in front; only the room around it grows.
                Some(Place::Hall) => dry * (1.0 - 0.3 * m) + self.hall.run(dry) * m,
                None => dry,
            };
        }
    }
}

/// Eight echoes of different lengths that keep feeding each other, which is what a large room does.
struct Hall { lines: [Delay; 8], soft: [f32; 8], early: Delay }
impl Hall {
    fn new() -> Self { Self { lines: [1687, 1931, 2333, 2707, 3089, 3433, 3851, 4219].map(Delay::new), soft: [0.0; 8], early: Delay::new(720) } }
    fn run(&mut self, x: f32) -> f32 {
        let x = self.early.run(x);
        let sum = self.soft.iter().sum::<f32>() * 0.25; let mut out = 0.0;
        for (i, (l, s)) in self.lines.iter_mut().zip(&mut self.soft).enumerate() {
            // About a second and a half of tail, with the highs dying first as they do in air.
            let decay = 10f32.powf(-3.0 * l.len() as f32 / (1.6 * SR));
            let y = l.run(x + (*s - sum));
            *s += (y * decay - *s) * 0.45;
            out += if i % 2 == 0 { y } else { -y };
        }
        out * 0.15
    }
}
