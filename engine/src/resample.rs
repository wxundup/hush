//! Keeps two devices with slightly different clocks in step, without clicks or drift.
use crate::dsp::SR;
use rtrb::Consumer;

const TAPS: usize = 32;
const PHASES: usize = 512;

/// Reads a stream at a speed that is nudged by a few parts per thousand so that the
/// amount waiting stays at the chosen safety margin.
pub struct Follower {
    table: Vec<[f32; TAPS]>, hist: [f32; TAPS], frac: f64, fill: f64, speed: f64, drift: f64,
    primed: bool, ramp: f32, pub gaps: u32,
}
impl Follower {
    pub fn new() -> Self {
        let bessel = |x: f64| { let (mut s, mut t) = (1.0, 1.0); for k in 1..30 { t *= (x / 2.0 / k as f64).powi(2); s += t; } s };
        let beta = 8.5;
        let table = (0..=PHASES).map(|p| {
            let mut row = [0f32; TAPS];
            for (i, r) in row.iter_mut().enumerate() {
                let x = i as f64 - (TAPS / 2 - 1) as f64 - p as f64 / PHASES as f64;
                let w = 1.0 - (x / (TAPS / 2) as f64).powi(2);
                let s = if x.abs() < 1e-9 { 1.0 } else { let a = std::f64::consts::PI * x * 0.97; a.sin() / a };
                *r = if w <= 0.0 { 0.0 } else { (0.97 * s * bessel(beta * w.sqrt()) / bessel(beta)) as f32 };
            }
            let sum: f32 = row.iter().sum(); for r in &mut row { *r /= sum; }
            row
        }).collect();
        Self { table, hist: [0.0; TAPS], frac: 0.0, fill: 0.0, speed: 1.0, drift: 0.0, primed: false, ramp: 0.0, gaps: 0 }
    }
    pub fn waiting_ms(&self) -> f32 { self.fill as f32 / 48.0 }

    /// Forgets everything that is waiting. The next read starts over with a fresh reserve.
    pub fn flush(&mut self, src: &mut Consumer<f32>) {
        if let Ok(c) = src.read_chunk(src.slots()) { c.commit_all(); }
        self.primed = false; self.hist = [0.0; TAPS]; self.frac = 0.0;
    }

    /// Fills `out`. `target` is how many samples to keep in reserve.
    pub fn read(&mut self, src: &mut Consumer<f32>, out: &mut [f32], target: usize) {
        let have = src.slots();
        if !self.primed {
            if have < target + out.len() { out.fill(0.0); return; }
            // Start from a fresh reserve instead of playing old audio late.
            if let Ok(c) = src.read_chunk(have - target - out.len()) { c.commit_all(); }
            self.primed = true; self.ramp = 0.0; self.fill = target as f64;
        }
        let k = (out.len() as f64 / SR as f64 / 1.5).min(1.0);
        self.fill += (src.slots().saturating_sub(out.len()) as f64 - self.fill) * k;
        let err = (self.fill - target as f64) / target.max(240) as f64;
        self.drift = (self.drift + err * k * 2e-4).clamp(-0.004, 0.004);
        self.speed = 1.0 + (err * 0.002).clamp(-0.004, 0.004) + self.drift;
        if self.fill > target as f64 + 9600.0 { self.primed = false; }
        for (n, o) in out.iter_mut().enumerate() {
            self.frac += self.speed;
            while self.frac >= 1.0 {
                match src.pop() {
                    Ok(v) => { self.hist.copy_within(1.., 0); self.hist[TAPS - 1] = v; self.frac -= 1.0; }
                    Err(_) => {
                        // Ran dry: fade what we have, wait for a new reserve, count it.
                        self.gaps += 1; self.primed = false; self.frac = 0.0;
                        let len = out.len();
                        let last = if n > 0 { out[n - 1] } else { 0.0 };
                        for (i, v) in out[n..].iter_mut().enumerate() { *v = last * (1.0 - i as f32 / 48.0).max(0.0); }
                        debug_assert!(n <= len);
                        return;
                    }
                }
            }
            let p = self.frac * PHASES as f64; let (i, f) = (p as usize, (p.fract()) as f32);
            let (a, b) = (&self.table[i], &self.table[(i + 1).min(PHASES)]);
            let mut s = 0.0;
            for t in 0..TAPS { s += self.hist[t] * (a[t] + (b[t] - a[t]) * f); }
            self.ramp = (self.ramp + 1.0 / 240.0).min(1.0);
            *o = s * self.ramp;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A sine crosses two clocks that disagree by 300 ppm for a minute: no gaps, and it stays a clean sine.
    #[test]
    fn follows_a_drifting_clock() {
        let (mut tx, mut rx) = rtrb::RingBuffer::new(48_000);
        let mut f = Follower::new();
        let (mut sent, mut t, mut out, mut all) = (0f64, 0u64, [0f32; 480], vec![]);
        for hop in 0..6000 {
            sent += 480.0 * 1.0003;
            while (t as f64) < sent { let _ = tx.push((t as f64 * 997.0 / 48_000.0 * std::f64::consts::TAU).sin() as f32 * 0.5); t += 1; }
            f.read(&mut rx, &mut out, 960);
            if hop > 4000 { all.extend_from_slice(&out); }
        }
        assert_eq!(f.gaps, 0);
        assert!((f.waiting_ms() - 20.0).abs() < 6.0, "reserve {}", f.waiting_ms());
        // Second difference of a clean 997 Hz sine is bounded; a click or gap breaks that bound.
        let w = 997.0 * std::f32::consts::TAU / 48_000.0; let bound = 0.5 * w * w * 1.2;
        let worst = all.windows(3).map(|v| (v[0] - 2.0 * v[1] + v[2]).abs()).fold(0.0, f32::max);
        assert!(worst < bound, "worst {worst} bound {bound}");
    }
}
