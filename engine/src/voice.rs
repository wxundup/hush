//! Changes how high, how big and how lively a voice sounds while keeping it a human voice.
//!
//! The voice is cut into single vibrations of the vocal cords, and those are laid back down closer together
//! or further apart. Each one still carries the shape of the throat it came from, so pitch and body size move
//! separately and the tiny irregularities that make a voice sound alive survive.
use crate::{dsp::*, settings::*};

/// Pitch is tracked at a quarter of the rate, which is plenty below 500 Hz.
const DOWN: usize = 4;
const STEP: usize = 240;
const LOW: f32 = 65.0;
const HIGH: f32 = 520.0;
const LAGS: usize = (SR as usize / DOWN) / LOW as usize + 2;
const WINDOW: usize = 300;
const RING: usize = 1 << 14;
const MASK: usize = RING - 1;
/// Spacing of the pieces when there is no pitch to follow.
const FREE: f64 = 240.0;

#[derive(Clone, Copy, Default)]
struct Mark { at: i64, voiced: bool, hz: f32 }

/// Finds the pitch every 5 ms.
struct Tracker { lp: [Biquad; 2], hp: Biquad, buf: Vec<f32>, phase: usize, last: f32, hold: u8, loud: f32 }
impl Tracker {
    fn new() -> Self {
        let lp = Biquad::new(Coef::lowpass(1000.0, 0.707));
        Self { lp: [lp; 2], hp: Biquad::new(Coef::highpass(55.0, 0.707)), buf: vec![0.0; WINDOW + LAGS + 2], phase: 0, last: 0.0, hold: 0, loud: 0.0 }
    }
    fn push(&mut self, x: &[f32]) {
        let n = x.len() / DOWN; self.buf.copy_within(n.., 0);
        let mut k = self.buf.len() - n;
        for &v in x {
            let y = self.lp.iter_mut().fold(self.hp.run(v), |a, f| f.run(a));
            if self.phase == 0 { self.buf[k] = y; k += 1; }
            self.phase = (self.phase + 1) % DOWN;
        }
    }
    /// Period in full-rate samples, or zero without a pitch.
    fn find(&mut self, usual: f32) -> f32 {
        let n = self.buf.len(); let now = &self.buf[n - WINDOW..];
        let e0: f32 = now.iter().map(|v| v * v).sum();
        // Room tone can hum at a pitch of its own. Only something near the level of your vowels is your voice.
        self.loud = e0.max(self.loud * 0.9995);
        if e0 < (WINDOW as f32 * 1e-8).max(self.loud * if self.last > 0.0 { 2e-4 } else { 1e-3 }) { self.last = 0.0; self.hold = 0; return 0.0; }
        let min = (SR / DOWN as f32 / HIGH) as usize;
        let mut c = [0f32; LAGS + 1];
        let mut e: f32 = self.buf[n - WINDOW - min + 1..n - min + 1].iter().map(|v| v * v).sum();
        for (lag, c) in c.iter_mut().enumerate().skip(min) {
            let past = &self.buf[n - WINDOW - lag..n - lag];
            e += past[0] * past[0] - self.buf[n - lag] * self.buf[n - lag];
            *c = now.iter().zip(past).map(|(a, b)| a * b).sum::<f32>() / (e0 * e.max(1e-12)).sqrt().max(1e-12);
        }
        // Twice the period fits as well as the period itself, so prefer short ones, and ones near the last answer.
        let (mut best, mut score, mut fit) = (0, 0f32, 0f32);
        for lag in min + 1..LAGS {
            if c[lag] < c[lag - 1] || c[lag] < c[lag + 1] { continue; }
            let near = if self.last > 0.0 { let d = (lag as f32 * DOWN as f32 / self.last).log2().abs(); 0.12 * (1.0 - d * 4.0).max(0.0) }
                // At the start of a word, expect the pitch you normally have.
                else if usual > 0.0 { -0.12 * (lag as f32 * DOWN as f32 / usual).log2().abs() } else { 0.0 };
            let s = c[lag] - 0.10 * (lag as f32 / LAGS as f32) + near;
            if s > score { score = s; best = lag; fit = c[lag] + near.min(0.0); }
        }
        let need = if self.last > 0.0 { 0.45 } else { 0.68 };
        if best == 0 || fit < need {
            // One doubtful moment in the middle of a vowel is not the end of the vowel.
            if self.last > 0.0 && self.hold < 2 { self.hold += 1; return self.last; }
            self.last = 0.0; self.hold = 0; return 0.0;
        }
        self.hold = 0;
        let (a, b, d) = (c[best - 1], c[best], c[best + 1]); let k = a - 2.0 * b + d;
        let lag = best as f32 + if k.abs() > 1e-9 { (0.5 * (a - d) / k).clamp(-0.5, 0.5) } else { 0.0 };
        self.last = lag * DOWN as f32; self.last
    }
}

const TAPS: usize = 16;
const PHASES: usize = 256;

pub struct VoiceChanger {
    track: Tracker, ring: Vec<f32>, low: Vec<f32>, low_f: Biquad, pos: i64, period: f32,
    marks: [Mark; 32], head: usize, next: f64, out: Vec<f32>, sinc: Vec<[f32; TAPS]>,
    usual: f32, said: u32, recent: Vec<f32>, snap: f32, mix: Glide, wide: Glide, running: bool,
    /// What went in and what came out, in Hz. Zero without a pitch.
    pub heard: f32, pub made: f32,
}
impl VoiceChanger {
    pub const DELAY: usize = 1440;
    pub fn new() -> Self {
        let sinc = (0..=PHASES).map(|p| {
            let mut row = [0f32; TAPS];
            for (i, r) in row.iter_mut().enumerate() {
                let x = i as f32 - (TAPS / 2 - 1) as f32 - p as f32 / PHASES as f32;
                let w = (std::f32::consts::FRAC_PI_2 * x / (TAPS / 2) as f32).cos().max(0.0).powi(2);
                let a = std::f32::consts::PI * x * 0.92;
                *r = w * if a.abs() < 1e-6 { 0.92 } else { 0.92 * a.sin() / a };
            }
            let s: f32 = row.iter().sum(); for r in &mut row { *r /= s; }
            row
        }).collect();
        Self { track: Tracker::new(), ring: vec![0.0; RING], low: vec![0.0; RING], low_f: Biquad::new(Coef::lowpass(900.0, 0.707)), pos: 0, period: 0.0,
            marks: [Mark::default(); 32], head: 0, next: 0.0, out: vec![0.0; RING], sinc, usual: 0.0, said: 0, recent: vec![], snap: 0.0,
            mix: Glide::new(0.0), wide: Glide::new(0.0), running: false, heard: 0.0, made: 0.0 }
    }
    pub fn active(&self) -> bool { self.running }

    pub fn run(&mut self, x: &mut Hop, v: &Voice, t: &InTune) {
        let on = v.on || t.on;
        self.mix.step(on as u8 as f32);
        if !on && self.mix.idle() {
            if self.running { *self = Self { usual: self.usual, recent: std::mem::take(&mut self.recent), sinc: std::mem::take(&mut self.sinc), ..Self::new() }; }
            return;
        }
        if !self.running { self.running = true; self.next = 0.0; }
        let size = if v.on { v.pitch * 0.3 + v.size } else { 0.0 };
        self.wide.step(size);
        for (i, half) in x.chunks_exact(STEP).enumerate() {
            for (k, &s) in half.iter().enumerate() { let at = (self.pos as usize + i * STEP + k) & MASK; self.ring[at] = s; self.low[at] = self.low_f.run(s); }
        }
        let start = self.pos;
        for half in x.chunks_exact(STEP) {
            self.track.push(half); self.period = self.track.find(if self.recent.len() > 20 { SR / (440.0 * 2f32.powf((self.usual - 69.0) / 12.0)) } else { 0.0 }); self.pos += STEP as i64;
            self.learn();
            self.place_marks();
        }
        self.lay(start, v, t);
        for (i, s) in x.iter_mut().enumerate() {
            let at = ((start + i as i64 - Self::DELAY as i64) as usize) & MASK;
            let y = std::mem::take(&mut self.out[at]);
            *s += (y - *s) * self.mix.at(i);
        }
    }

    /// Your middle pitch over the last few seconds of talking. A median, so one odd sound cannot move it.
    fn learn(&mut self) {
        if self.period == 0.0 { return; }
        self.said += 1; if self.said % 4 != 0 { return; }
        if self.recent.len() == 256 { self.recent.remove(0); }
        self.recent.push(69.0 + 12.0 * (SR / self.period / 440.0).log2());
        let mut v = self.recent.clone(); let mid = v.len() / 2;
        let m = *v.select_nth_unstable_by(mid, f32::total_cmp).1;
        self.usual += (m - self.usual) * if self.recent.len() < 40 { 0.5 } else { 0.1 };
    }

    fn mark(&self, back: usize) -> Mark { self.marks[(self.head + 32 - 1 - back) % 32] }

    /// Puts one mark on every vibration, always at the same spot of the wave.
    fn place_marks(&mut self) {
        let voiced = self.period > 0.0;
        let t = if voiced { self.period as f64 } else { FREE };
        loop {
            let last = self.mark(0);
            if last.at < self.pos - RING as i64 / 2 { self.push_mark(Mark { at: self.pos - 960, voiced: false, hz: 0.0 }); continue; }
            let reach = if voiced { t * 0.2 } else { 0.0 };
            // Everything the comparison below touches has to have arrived.
            if last.at as f64 + t * if last.voiced || !voiced { 1.2 } else { 1.5 } + reach + 4.0 >= self.pos as f64 { return; }
            let guess = last.at + t as i64;
            let at = if !voiced { guess }
                else if !last.voiced { self.peak(last.at + (t * 0.5) as i64, last.at + (t * 1.5) as i64) }
                else { self.match_wave(last.at, guess, (t * 0.2) as i64, (t * 0.6) as i64, (t * 0.2) as i64) };
            self.push_mark(Mark { at, voiced, hz: if voiced { SR / t as f32 } else { 0.0 } });
        }
    }
    fn push_mark(&mut self, m: Mark) { self.marks[self.head] = m; self.head = (self.head + 1) % 32; }
    /// The strongest moment, which is where the vocal cords snap shut.
    fn peak(&self, a: i64, b: i64) -> i64 { (a..b.max(a + 1)).max_by(|&p, &q| self.low[p as usize & MASK].abs().total_cmp(&self.low[q as usize & MASK].abs())).unwrap_or(a) }
    fn match_wave(&self, from: i64, guess: i64, reach: i64, back: i64, ahead: i64) -> i64 {
        let (mut best, mut top) = (guess, f32::MIN);
        for at in guess - reach..=guess + reach {
            let (mut ab, mut bb, mut i) = (0f32, 1e-9f32, -back);
            while i <= ahead { let (a, b) = (self.low[(from + i) as usize & MASK], self.low[(at + i) as usize & MASK]); ab += a * b; bb += b * b; i += 3; }
            let s = ab / bb.sqrt();
            if s > top { top = s; best = at; }
        }
        // A light pull towards the peak stops slow slipping along the wave.
        let p = self.peak(best - 4, best + 5);
        best + (p - best).signum()
    }

    fn lay(&mut self, start: i64, v: &Voice, t: &InTune) {
        let ready = start + HOP as i64;
        let end = (ready - Self::DELAY as i64) as f64;
        if self.next < end - 4800.0 { self.next = end - HOP as f64; }
        let body = 2f64.powf(self.wide.v as f64 / 12.0);
        // Consonants hint at body size too, but bending them as far as vowels makes a lisp.
        let hiss = body.powf(0.5);
        loop {
            // The piece nearest to where the output has got to, as long as all of it has arrived.
            let whole = |n: usize| { let m = self.mark(n); let next = if n > 0 { self.mark(n - 1).at } else if m.voiced && self.period > 0.0 { m.at + self.period as i64 } else { m.at + FREE as i64 }; (m, next) };
            let mut n = 0;
            while n < 28 && { let (m, next) = whole(n); next + TAPS as i64 / 2 + 1 > ready || (self.mark(n + 1).at as f64 - self.next).abs() <= (m.at as f64 - self.next).abs() } { n += 1; }
            let ((m, after), before) = (whole(n), self.mark(n + 1));
            let b = if m.voiced { body } else { hiss };
            let (left, right) = (((m.at - before.at) as f64).clamp(48.0, 800.0), ((after - m.at) as f64).clamp(48.0, 800.0));
            if self.next - left / b >= end { break; }
            let ratio = if m.voiced { self.bend(m.hz, v, t) } else { self.heard = 0.0; self.made = 0.0; 1.0 };
            self.stamp(m.at, left, right, b, ratio.powf(-0.5), start - Self::DELAY as i64);
            self.next += right / ratio as f64;
        }
    }

    /// How much faster than now the voice should vibrate.
    fn bend(&mut self, hz: f32, v: &Voice, t: &InTune) -> f32 {
        let note = 69.0 + 12.0 * (hz / 440.0).log2();
        if self.usual == 0.0 { self.usual = note; }
        let mut to = note;
        if v.on { to = self.usual + (note - self.usual).clamp(-9.0, 9.0) * v.lively + (note - self.usual) - (note - self.usual).clamp(-9.0, 9.0) + v.pitch; }
        if t.on {
            let goal = nearest(to, t.key, t.scale);
            // Gliding the correction, not the voice, keeps vibrato and slides alive at low speed settings.
            let k = 1.0 - (-1000.0 / (hz * t.speed.max(1.0))).exp();
            self.snap += ((goal - to) - self.snap) * k;
            to += self.snap * t.amount;
        }
        let made = 440.0 * 2f32.powf((to - 69.0) / 12.0);
        self.heard = hz; self.made = made.clamp(40.0, 1200.0);
        self.made / hz
    }

    /// Adds one piece of voice to the output, stretched or squeezed to the wanted body size.
    fn stamp(&mut self, at: i64, left: f64, right: f64, body: f64, gain: f32, first_open: i64) {
        let (from, to) = (((self.next - left / body).ceil() as i64).max(first_open), (self.next + right / body).floor() as i64);
        for o in from..=to {
            let d = (o as f64 - self.next) * body;
            let w = 0.5 + 0.5 * (std::f64::consts::PI * d / if d < 0.0 { left } else { right }).cos() as f32;
            let p = at as f64 + d; let i = p.floor(); let f = (p - i) as f32 * PHASES as f32;
            let (a, b, f) = (&self.sinc[f as usize], &self.sinc[(f as usize + 1).min(PHASES)], f.fract());
            let first = i as i64 - (TAPS as i64 / 2 - 1);
            let mut s = 0.0;
            for k in 0..TAPS { s += self.ring[(first + k as i64) as usize & MASK] * (a[k] + (b[k] - a[k]) * f); }
            self.out[o as usize & MASK] += s * w * gain;
        }
    }
}

/// The closest note of the chosen scale.
fn nearest(note: f32, key: Key, scale: Scale) -> f32 {
    let steps: &[i32] = match scale { Scale::All => return note.round(), Scale::Major => &[0, 2, 4, 5, 7, 9, 11], Scale::Minor => &[0, 2, 3, 5, 7, 8, 10] };
    let base = note.round() as i32;
    (base - 3..=base + 3).filter(|n| steps.contains(&(n - key as i32).rem_euclid(12))).map(|n| n as f32).min_by(|a, b| (a - note).abs().total_cmp(&(b - note).abs())).unwrap_or(note)
}
