//! Watches the picture the way a camera operator would: how noisy, how bright, what tint, where the person is.
//! Everything moves slowly, so the picture never pumps.
use crate::{gpu::{PERSON, Params, TILES}, look::{GRADES, Look}};

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading { /// Grain of the raw camera, 0 to 1 of full brightness.
    pub noise: f32, pub gain: f32, pub warmth: f32, pub person: bool, pub still: bool, pub bright: f32 }

pub struct Brain { sigma: [f32; 2], wb: [f32; 3], ev: f32, view: [f32; 4], seen: bool, person: bool, pub read: Reading, tiles: Vec<f32>, frame: u32 }
impl Default for Brain { fn default() -> Self { Self { sigma: [0.012, 0.01], wb: [1.0; 3], ev: 0.0, view: [0.0, 0.0, 1.0, 1.0], seen: false, person: false, read: Default::default(), tiles: vec![], frame: 0 } } }

fn lin(v: f32) -> f32 { if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }
fn pick(v: &mut [f32], at: f32) -> f32 { if v.is_empty() { return 0.0; } v.sort_by(f32::total_cmp); v[((v.len() - 1) as f32 * at) as usize] }

impl Brain {
    /// Takes in the tile numbers of the newest picture. `dt` is seconds since the last one.
    pub fn see(&mut self, stats: &[f32], mask: Option<&[f32]>, look: &Look, dt: f32, aspect: f32) {
        self.tiles = stats.to_vec(); let first = !self.seen; let ease = |t: f32| if first { 1.0 } else { 1.0 - (-dt / t).exp() }; let n = TILES.0 * TILES.1;
        let tile = |i: usize| &stats[i * 6..i * 6 + 6];
        // Noise is what still changes in the calmest parts. Clipped tiles say nothing about it.
        let ok: Vec<usize> = (0..n).filter(|&i| { let t = tile(i); let y = 0.25 * t[0] + 0.5 * t[1] + 0.25 * t[2]; y > 0.03 && y < 0.93 }).collect();
        let mut dy: Vec<f32> = ok.iter().map(|&i| tile(i)[3]).collect(); let mut dc: Vec<f32> = ok.iter().map(|&i| tile(i)[4]).collect(); let mut hp: Vec<f32> = ok.iter().map(|&i| tile(i)[5]).collect();
        let (ty, tc, sp) = (pick(&mut dy, 0.35) / 1.128, pick(&mut dc, 0.35) / 1.128, pick(&mut hp, 0.2) / 4.8);
        self.read.still = ty < 1e-4 && !first;
        if !self.read.still { let y = if first { sp } else { ty.min(sp * 2.5 + 0.004) }; let k = ease(0.5); self.sigma[0] += (y.clamp(0.0, 0.08) - self.sigma[0]) * k; if !first { self.sigma[1] += (tc.clamp(0.0, 0.08) - self.sigma[1]) * k; } }
        self.read.noise = self.sigma[0];

        let on = |i: usize| mask.map_or(0.0, |m| { let (x, y) = (i % TILES.0, i / TILES.0); m[((y * 2 + 1) * PERSON.1 as usize / (2 * TILES.1)) * PERSON.0 as usize + (x * 2 + 1) * PERSON.0 as usize / (2 * TILES.0)] });
        let share = (0..n).map(on).sum::<f32>() / n as f32; self.person = share > 0.03; self.read.person = self.person;
        // Tint: only surfaces that are nearly gray can tell. A wall lit blue on purpose stays blue.
        let (mut s, mut w) = ([0f32; 3], 0f32);
        for i in 0..n { let t = tile(i); let (hi, lo) = (t[0].max(t[1]).max(t[2]), t[0].min(t[1]).min(t[2])); if hi < 0.12 || hi > 0.97 { continue; } let sat = (hi - lo) / hi; let k = (1.0 - sat / 0.38).max(0.0).powi(2) * hi * (1.0 - 0.8 * on(i)); for c in 0..3 { s[c] += k * lin(t[c]); } w += k; }
        let mut want = [1f32; 3];
        if w > 12.0 { let g = (s[0] * s[1] * s[2]).powf(1.0 / 3.0).max(1e-4); let sure = (w / 120.0).min(1.0); for c in 0..3 { want[c] = (g / s[c].max(1e-4)).clamp(0.62, 1.6).powf(sure); } }
        let k = ease(1.2); for c in 0..3 { self.wb[c] += (want[c] - self.wb[c]) * k; } self.read.warmth = self.wb[0] - self.wb[2];
        // Brightness: half the person, half the room, and only part of the way, so dark skin and dark rooms stay what they are.
        // A lamp or a screen behind someone may go white, so with a person only their own highlights hold the light back.
        let (mut a, mut b, mut wa, mut wb, mut high) = (0.0, 0.0, 0.0, 0.0, vec![]);
        for i in 0..n { let t = tile(i); let y = (0.2126 * lin(t[0]) + 0.7152 * lin(t[1]) + 0.0722 * lin(t[2])).max(1e-3).ln(); let m = on(i); a += m * y; wa += m; b += (1.0 - m) * y; wb += 1.0 - m; if !self.person || m > 0.5 { high.push(t[0].max(t[1]).max(t[2])); } }
        let room = if wb > 1.0 { b / wb } else { a / wa.max(1e-3) }; let mean = if self.person { 0.6 * a / wa + 0.4 * room } else { room }; let top = lin(pick(&mut high, 0.93)).max(0.02);
        let want = ((0.17f32.ln() - mean) * 0.5).clamp(-0.7, 1.1).min((1.1 / top).ln().max(0.12)); self.ev += (want - self.ev) * ease(1.0); self.read.bright = mean.exp(); self.read.gain = self.ev;

        // Framing: keep the head in the upper third, move only when it is worth moving.
        let f = &look.framing; let mut to = [0.0, 0.0, 1.0, 1.0];
        if f.on { let z = 1.0 / f.zoom; let (mut cx, mut cy) = (0.5 + f.x * 0.5 * (1.0 - z), 0.5 + f.y * 0.5 * (1.0 - z));
            if f.follow && self.person && let Some(m) = mask { let (w, h) = (PERSON.0 as usize, PERSON.1 as usize); let top = (0..h).find(|y| (0..w).step_by(4).filter(|x| m[y * w + x] > 0.6).count() >= 4).unwrap_or(0); let band = (top..(top + h * 2 / 5).min(h)).step_by(4); let (mut sx, mut sw) = (0.0, 0.0); for y in band { for x in (0..w).step_by(4) { let v = m[y * w + x]; if v > 0.6 { sx += x as f32 * v; sw += v; } } }
                if sw > 0.0 { cx = sx / sw / w as f32 + f.x * 0.25 * z; cy = top as f32 / h as f32 - 0.09 * z + 0.5 * z + f.y * 0.25 * z; } }
            to = [(cx - z / 2.0).clamp(0.0, 1.0 - z), (cy - z / 2.0).clamp(0.0, 1.0 - z), z, z]; }
        let off = (to[0] - self.view[0]).hypot(to[1] - self.view[1]) / self.view[2]; let speed = 1.6 - 1.3 * f.speed; let k = if (to[2] - self.view[2]).abs() > 1e-3 || !f.follow { ease(0.25) } else { ease(speed) * ((off - 0.015) / 0.06).clamp(0.0, 1.0) }; for i in 0..4 { self.view[i] += (to[i] - self.view[i]) * k; }
        let _ = aspect; self.seen = true; self.frame = self.frame.wrapping_add(1);
    }
    /// Everything the shader needs, from the settings and what was seen.
    pub fn params(&self, l: &Look, out: (u32, u32), src: (u32, u32), person: bool, near: Option<f32>) -> Params {
        let s = l.strength; let on = |b: bool, v: f32| if b { v * s } else { 0.0 }; let clean = on(l.clean.on, l.clean.amount); let trail = on(l.clean.on, l.clean.trail);
        // Shape: crop so the picture fills the wider screen without stretching.
        let mut v = self.view; let (a, b) = (src.0 as f32 / src.1 as f32, out.0 as f32 / out.1 as f32); if a < b * 0.995 { let k = a / b; v[1] += v[3] * (1.0 - k) * 0.35; v[3] *= k; } else if a > b * 1.005 { let k = b / a; v[0] += v[2] * (1.0 - k) * 0.5; v[2] *= k; }
        let w = on(l.white.on, l.white.amount); let mut g = [0f32; 3]; for c in 0..3 { g[c] = self.wb[c].powf(w); } let (t, m) = (on(l.white.on, l.white.warmth), on(l.white.on, l.white.tint)); g[0] *= 1.0 + 0.22 * t + 0.06 * m; g[1] *= 1.0 - 0.12 * m; g[2] *= 1.0 - 0.28 * t + 0.06 * m;
        let y = 0.2126 * g[0] + 0.7152 * g[1] + 0.0722 * g[2]; let ev = on(l.light.on, l.light.amount) * self.ev + on(l.light.on, l.light.brightness) * 0.9; for c in &mut g { *c *= ev.exp() / y; }
        let gr = GRADES.iter().find(|g| g.0 == l.color.look).unwrap_or(&GRADES[0]); let ga = on(l.color.on, l.color.amount); let blur = on(l.blur.on && person, l.blur.amount); let room = if person { 1.0 } else { 0.0 };
        Params { src: [0.0; 2], out: [0.0; 2], view: v, noise: [self.sigma[0], self.sigma[1].max(self.sigma[0] * 0.3), clean * 1.4, 1.0 + trail * 22.0 * (clean * 3.0).min(1.0)], a: [on(l.clean.on, l.clean.blocks), on(l.detail.on, l.detail.amount), 0.3 + 1.2 * l.detail.fine, on(l.skin.on, l.skin.amount)],
            gain: [g[0], g[1], g[2], (on(l.color.on, l.color.contrast) * 0.6 + gr.4 * ga).clamp(-0.6, 1.0)], b: [blur * blur.sqrt() * out.1 as f32 * 0.055, l.blur.glow, if near.is_some() { l.blur.depth } else { 0.0 }, l.blur.edge],
            c: [1.0 - 0.75 * on(l.room.on, l.room.dim) * room, on(l.room.on, l.room.color) * room, 0.9 * on(l.light.on, l.light.face) * room, on(l.color.on, l.color.saturation)],
            shadow: [gr.1[0] * ga, gr.1[1] * ga, gr.1[2] * ga, gr.5 * ga], high: [gr.2[0] * ga, gr.2[1] * ga, gr.2[2] * ga, 1.0 + (gr.3 - 1.0) * ga],
            lens: [on(l.lens.on, l.lens.bloom) * 0.35, on(l.lens.on, l.lens.vignette), on(l.lens.on, l.lens.grain), (self.frame % 997) as f32], d: [near.unwrap_or(0.0), room, near.is_some() as u8 as f32, 0.0], e: [l.mirror as u8 as f32, 0.0, 0.0, 1.0], ..Default::default() }
    }
    pub fn view(&self) -> [f32; 4] { self.view }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A dark room, a person in the middle, and a screen behind them. Returns how much light Hush adds.
    fn light(person: f32, screen: usize, mask: bool) -> f32 {
        let (w, h) = TILES; let mut t = vec![]; for i in 0..w * h { let (x, y) = (i % w, i / w); let me = (w / 3..w * 2 / 3).contains(&x) && y > h / 4; let v = if me { person } else if i < screen { 1.0 } else { 0.12 }; t.extend([v, v, v, 0.01, 0.01, 0.03]); }
        let (pw, ph) = (PERSON.0 as usize, PERSON.1 as usize); let m: Vec<f32> = (0..pw * ph).map(|i| if (pw / 3..pw * 2 / 3).contains(&(i % pw)) && i / pw > ph / 4 { 1.0 } else { 0.0 }).collect();
        let mut b = Brain::default(); for _ in 0..90 { b.see(&t, mask.then_some(&m[..]), &Look::default(), 1.0 / 30.0, 1.0); } b.read.gain
    }
    #[test]
    fn a_screen_behind_you_does_not_keep_you_dark() {
        let none = light(0.2, 0, true); let lit = light(0.2, TILES.0 * TILES.1 / 8, true); assert!(none > 0.6, "{none}"); assert!((none - lit).abs() < 0.3, "{none} without a screen, {lit} with one");
        assert!(light(0.75, 0, true) < 0.35, "a well lit face must not be washed out");
    }
}
