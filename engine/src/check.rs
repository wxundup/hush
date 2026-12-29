//! Mic check: listens to the room and to you, explains what is wrong, and sets everything up.
use crate::{dsp::*, repair::HumFilter, settings::*, tone::Analyzer};
use serde::Serialize;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report { pub noise_db: f32, pub voice_db: f32, pub snr: f32, pub hum: f32, pub clipped: f32, pub decay: f32, pub top_hz: f32, pub sibilance: f32, pub notes: Vec<Note> }
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note { pub id: &'static str, pub level: u8, pub text: String }

fn hops(x: &[f32]) -> Vec<f32> { x.chunks_exact(HOP).map(|h| pow_db(power(h))).collect() }
fn pct(v: &[f32], p: f32) -> f32 { if v.is_empty() { return -90.0; } let mut s = v.to_vec(); s.sort_by(f32::total_cmp); s[((s.len() - 1) as f32 * p) as usize] }

/// How long sound lingers: fits every clean fall in level after a syllable and keeps the slow ones,
/// because a voice can stop faster than a room but never slower. Zero means noise hid the answer.
fn decay_time(x: &[f32]) -> f32 {
    let mut hp = Biquad::new(Coef::highpass(400.0, 0.707)); let mut lp = Biquad::new(Coef::lowpass(4000.0, 0.707));
    let y: Vec<f32> = x.iter().map(|&v| lp.run(hp.run(v))).collect();
    let e: Vec<f32> = y.windows(HOP * 2).step_by(HOP).map(|w| pow_db(power(w))).collect();
    let floor = pct(&e, 0.05) + 8.0;
    let mut t = vec![];
    let mut i = 1;
    while i + 1 < e.len() {
        if e[i] < e[i - 1] {
            let a = i - 1; let mut b = i;
            while b + 1 < e.len() && e[b + 1] < e[b] + 0.3 && e[b + 1] > floor { b += 1; }
            if b - a >= 8 && e[a] - e[b] > 12.0 {
                // Skip the first 30 ms, where the voice itself is still ending.
                let p = &e[a + 3..=b]; let n = p.len() as f32;
                let (mx, my) = ((n - 1.0) / 2.0, p.iter().sum::<f32>() / n);
                let (mut u, mut d) = (0.0, 0.0);
                for (j, v) in p.iter().enumerate() { u += (j as f32 - mx) * (v - my); d += (j as f32 - mx).powi(2); }
                let slope = u / d; // dB per 10 ms
                if slope < -0.2 { t.push(-0.6 / slope); }
            }
            i = b;
        }
        i += 1;
    }
    if t.len() < 3 { return 0.0; }
    pct(&t, 0.6).clamp(0.1, 1.5)
}

pub fn analyze(quiet: &[f32], talk: &[f32]) -> Report { let mut r = measure(quiet, talk); r.notes = notes(&r); r }
/// For a recording: `floor` is the level of its quietest moments, which can be shorter than any pause.
pub fn analyze_file(quiet: &[f32], talk: &[f32], floor: f32) -> Report { let mut r = measure(quiet, talk); r.noise_db = r.noise_db.min(floor); r.snr = r.voice_db - r.noise_db; r.notes = file_notes(&r); r }

fn measure(quiet: &[f32], talk: &[f32]) -> Report {
    let mut r = Report::default();
    let q = hops(quiet); let t = hops(talk);
    r.noise_db = pct(&q, 0.5);
    let loud = pct(&t, 0.95);
    let speech: Vec<f32> = t.iter().copied().filter(|v| *v > (loud - 25.0).max(r.noise_db + 4.0)).collect();
    r.voice_db = pow_db(speech.iter().map(|d| 10f32.powf(d / 10.0)).sum::<f32>() / speech.len().max(1) as f32);
    r.snr = r.voice_db - r.noise_db;

    let mut hum = HumFilter::new(); let off = Hum { on: false, ..Default::default() };
    let mut lp = [0f32; HOP];
    for h in quiet.chunks_exact(HOP) { lp.copy_from_slice(h); hum.run(&mut lp, &off, 1.0); }
    r.hum = if hum.found > 0.0 && r.noise_db > -80.0 { hum.found } else { 0.0 };

    let top = peak(talk);
    if top > 0.3 {
        let (mut run, mut hit) = (0, 0);
        for v in talk { if v.abs() > top * 0.995 { run += 1; if run == 3 { hit += 1; } } else { run = 0; } }
        r.clipped = hit as f32 / (talk.len() as f32 / SR);
    }
    r.decay = decay_time(talk);

    let (mut a, mut b) = (Analyzer::new(), Analyzer::new());
    let (mut voice, mut room) = (vec![0f32; a.pow.len()], vec![0f32; a.pow.len()]);
    let mut h = [0f32; HOP];
    for (i, c) in talk.chunks_exact(HOP).enumerate() { h.copy_from_slice(c); a.push(&h); if i > 4 && t[i] > loud - 25.0 { a.update(); for (v, p) in voice.iter_mut().zip(&a.pow) { *v += p; } } }
    for (i, c) in quiet.chunks_exact(HOP).enumerate() { h.copy_from_slice(c); b.push(&h); if i > 4 { b.update(); for (v, p) in room.iter_mut().zip(&b.pow) { *v += p; } } }
    let (nv, nr) = (speech.len().max(1) as f32, (q.len().max(6) - 5) as f32);
    a.pow = voice.iter().map(|v| v / nv).collect(); b.pow = room.iter().map(|v| v / nr).collect();
    let mid = pow_db(a.band(400.0, 2000.0));
    r.top_hz = 3000.0;
    for f in [4000.0f32, 5000.0, 6300.0, 8000.0, 10000.0, 12500.0, 16000.0] {
        let v = a.band(f / 1.12, f * 1.12);
        if pow_db(v) > mid - 48.0 && v > 2.0 * b.band(f / 1.12, f * 1.12) { r.top_hz = f; }
    }
    r.sibilance = pow_db(a.band(5000.0, 9000.0)) - mid;
    r
}

fn file_notes(r: &Report) -> Vec<Note> {
    let mut n = vec![]; let mut add = |id, level, text: String| n.push(Note { id, level, text });
    add("noise", if r.snr < 15.0 { 2 } else { (r.snr < 32.0) as u8 }, if r.snr < 32.0 { format!("Background noise, only {:.0} dB below the voice. Removed.", r.snr) } else { format!("Quiet background, {:.0} dB below the voice.", r.snr.min(90.0)) });
    match r.decay { d if d > 0.35 => add("room", if d > 0.55 { 2 } else { 1 }, format!("Room echo of about {d:.1} s. Turned down.")), d if d > 0.0 => add("room", 0, "Hardly any room echo.".into()), _ => {} }
    if r.hum > 0.0 { add("hum", 1, format!("Electrical hum at {:.0} Hz. Filtered out.", r.hum)); }
    if r.clipped > 0.5 { add("clip", 2, "The loud parts are distorted. Hush rebuilds the peaks, but cannot bring everything back.".into()); }
    match r.voice_db { v if v < -42.0 => add("autoGain", 1, format!("The voice is very quiet at {v:.0} dB. Turned up.")), v if v > -14.0 => add("autoGain", 1, format!("The voice is very loud at {v:.0} dB. Turned down.")), _ => add("autoGain", 0, "The voice level is healthy.".into()) }
    if r.top_hz < 7000.0 { add("detail", 1, format!("Little above {:.0} kHz, so it sounds muffled. The highs are being rebuilt.", r.top_hz / 1000.0)); }
    n
}

fn notes(r: &Report) -> Vec<Note> {
    let mut n = vec![];
    let mut add = |id, level, text: String| n.push(Note { id, level, text });
    match r.snr {
        s if s < 15.0 => add("noise", 2, format!("Your room is loud: only {s:.0} dB quieter than your voice. Noise removal is at full.")),
        s if s < 32.0 => add("noise", 1, format!("Some background noise, {s:.0} dB below your voice.")),
        s => add("noise", 0, format!("Quiet background, {s:.0} dB below your voice.")),
    }
    match r.decay {
        d if d > 0.55 => add("room", 2, format!("Your room echoes for about {d:.1} s. Room echo removal is turned up.")),
        d if d > 0.35 => add("room", 1, format!("A little room echo, about {d:.1} s.")),
        d if d == 0.0 => {}
        _ => add("room", 0, "Hardly any room echo.".into()),
    }
    if r.hum > 0.0 { add("hum", 1, format!("Electrical hum at {:.0} Hz, now filtered out.", r.hum)); }
    if r.clipped > 0.5 { add("clip", 2, "Your mic distorts when you get loud. Hush repairs the peaks, but lowering the mic level in Windows works better.".into()); }
    match r.voice_db {
        v if v < -42.0 => add("autoGain", 1, format!("Your mic is very quiet at {v:.0} dB. Auto gain will lift it.")),
        v if v > -14.0 => add("autoGain", 1, format!("Your mic runs hot at {v:.0} dB. Auto gain will bring it down.")),
        _ => add("autoGain", 0, "Your mic level is healthy.".into()),
    }
    if r.top_hz < 7000.0 { add("detail", 1, format!("Your mic captures little above {:.0} kHz, so it sounds muffled. Top end is being rebuilt.", r.top_hz / 1000.0)); }
    n
}

/// Turns the measurements into settings, starting from the Studio preset.
pub fn recommend(r: &Report, keep: &Sound) -> Sound {
    let mut s = Sound { echo: keep.echo.clone(), limiter: keep.limiter.clone(), voice: keep.voice.clone(), in_tune: keep.in_tune.clone(), effect: keep.effect.clone(), ..Default::default() };
    s.noise.engine = keep.noise.engine;
    s.noise.amount = match r.snr { v if v < 15.0 => 1.0, v if v < 32.0 => 0.94, v if v < 50.0 => 0.85, _ => 0.7 };
    if r.decay > 0.0 {
        s.room.on = r.decay > 0.22;
        s.room.amount = ((r.decay - 0.15) * 1.3).clamp(0.2, 0.85);
        s.room.decay = r.decay.clamp(0.2, 1.2);
    }
    s.hum = Hum { on: true, amount: if r.hum > 0.0 { 1.0 } else { 0.8 }, ..Default::default() };
    s.clip.sensitivity = if r.clipped > 0.5 { 0.8 } else { 0.4 };
    s.focus.amount = match r.snr { v if v < 15.0 => 0.7, v if v < 32.0 => 0.5, _ => 0.3 };
    s.auto_gain.max_boost = (s.auto_gain.target - r.voice_db + 12.0).clamp(12.0, 36.0);
    s.detail.on = r.top_hz < 7000.0;
    s.detail.amount = if r.top_hz < 5000.0 { 0.6 } else { 0.4 };
    if s.detail.on { s.auto_tone.amount = 0.8; }
    s.de_ess.amount = ((r.sibilance + 16.0) / 16.0).clamp(0.25, 0.8);
    s
}
