//! The full path from microphone to clean voice, 10 ms at a time.
use crate::{dsp::*, echo::EchoRemover, level::*, repair::*, effect::Effects, settings::*, spectral::Spectral, tone::*, voice::VoiceChanger};
use nnnoiseless::DenoiseState;
use serde::Serialize;
use std::collections::VecDeque;

pub const VIEW: usize = 72;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readings {
    pub noise: f32, pub room: f32, pub echo: f32, pub hum: f32, pub pops: f32, pub clip: f32, pub focus: f32,
    pub auto_gain: f32, pub shout: f32, pub loudness: f32, pub compressor: f32, pub limiter: f32, pub de_ess: f32,
    pub lufs: f32, pub speech_level: f32, pub pitch_in: f32, pub pitch_out: f32, pub vad: f32, pub loading: bool, pub delay_ms: f32,
    pub curve: [f32; BANDS], pub before: Vec<f32>, pub after: Vec<f32>, pub problem: Option<String>,
}
impl Default for Readings {
    fn default() -> Self {
        Self { noise: 0.0, room: 0.0, echo: 0.0, hum: 0.0, pops: 0.0, clip: 0.0, focus: 0.0, auto_gain: 0.0, shout: 0.0, loudness: 0.0, compressor: 0.0, limiter: 0.0, de_ess: 0.0,
            lufs: -70.0, speech_level: -60.0, pitch_in: 0.0, pitch_out: 0.0, vad: 0.0, loading: false, delay_ms: 0.0, curve: [0.0; BANDS], before: vec![-100.0; VIEW], after: vec![-100.0; VIEW], problem: None }
    }
}

pub struct Chain {
    declip: Declip, rumble: RumbleFilter, hum: HumFilter, echo: EchoRemover, pub spectral: Spectral,
    vad: Box<DenoiseState<'static>>, vad_out: [f32; HOP], speech: f32,
    pops: BandTamer, gate: Gate, pub gain: AutoGainer, pub tone: ToneMatch, eq: Equalizer, detail: Exciter, deess: BandTamer,
    voice: VoiceChanger, effect: Effects, comp: Comp, leveler: Leveler, limiter: PeakLimiter, boost: Glide,
    raw: Vec<f32>, raw_at: usize, wet: Glide, shutter: Shutter,
    before: Analyzer, after: Analyzer, tick: u32, pub read: Readings,
    /// The untouched mic, delayed to line up with the output, for before/after listening.
    pub original: Hop,
}

/// Mute and push to talk. The sound arrives here late, so it can finish fading out just before the moment the key was let go.
struct Shutter { past: VecDeque<(bool, usize)>, open: f32 }
impl Shutter {
    const PAST: usize = 64;
    fn new() -> Self { Self { past: VecDeque::with_capacity(Self::PAST + 1), open: 1.0 } }
    fn run(&mut self, x: &mut Hop, shut: bool, delay: usize) {
        self.past.push_back((shut, delay)); if self.past.len() > Self::PAST { self.past.pop_front(); }
        // While a part switches on or off the delay is between two values, so cover both.
        let recent = || self.past.iter().rev().take(50).map(|p| p.1);
        let (short, long) = (recent().min().unwrap_or(delay), recent().max().unwrap_or(delay));
        let now = self.past.len() - 1; let from = now.saturating_sub(long.div_ceil(HOP)); let to = (now + 2).saturating_sub(short.div_ceil(HOP)).min(now);
        let end = if self.past.range(from..=to).any(|p| p.0) { 0.0 } else { 1.0 };
        let ramp = short.clamp(1, HOP) as f32;
        for (i, v) in x.iter_mut().enumerate() { *v *= self.open + (end - self.open) * ((i + 1) as f32 / ramp).min(1.0); }
        self.open = end;
    }
}

/// Where the slow-moving parts stand: how loud the voice is and how it sounds.
#[derive(Clone)]
pub struct Settled { gain: AutoGainer, leveler: Leveler, tone: ([f32; BANDS], f32, [f32; BANDS]) }

impl Chain {
    pub fn settled(&self) -> Settled { Settled { gain: self.gain.clone(), leveler: self.leveler.clone(), tone: (self.tone.avg, self.tone.n, self.tone.curve) } }
    pub fn settle(&mut self, s: &Settled) { self.gain = s.gain.clone(); self.leveler = s.leveler.clone(); (self.tone.avg, self.tone.n, self.tone.curve) = s.tone; }

    /// `wait` is for offline work: block until the noise model is ready.
    pub fn new(wait: bool) -> Self {
        Self { declip: Declip::new(), rumble: RumbleFilter::new(), hum: HumFilter::new(), echo: EchoRemover::new(), spectral: Spectral::new(wait),
            vad: DenoiseState::new(), vad_out: [0.0; HOP], speech: 0.0,
            pops: BandTamer::new(false), gate: Gate::new(), gain: AutoGainer::new(), tone: ToneMatch::new(), eq: Equalizer::new(), detail: Exciter::new(), deess: BandTamer::new(true),
            voice: VoiceChanger::new(), effect: Effects::new(), comp: Comp::new(), leveler: Leveler::new(), limiter: PeakLimiter::new(), boost: Glide::new(0.0),
            raw: vec![0.0; 1 << 14], raw_at: 0, wet: Glide::new(1.0), shutter: Shutter::new(),
            before: Analyzer::new(), after: Analyzer::new(), tick: 0, read: Readings::default(), original: [0.0; HOP] }
    }

    /// Samples between a sound arriving and leaving, not counting the 10 ms needed to collect a hop.
    pub fn delay(&self) -> usize { self.front_delay() + self.back_delay() }
    pub fn front_delay(&self) -> usize { Declip::DELAY + if self.echo.active() { EchoRemover::DELAY } else { 0 } + self.spectral.delay() }
    pub fn back_delay(&self) -> usize { PeakLimiter::DELAY + if self.voice.active() { VoiceChanger::DELAY } else { 0 } }

    /// The slow half: repairs, noise and echo. Cleaning a file keeps the result of this.
    pub fn front(&mut self, x: &mut Hop, reference: &Hop, s: &Sound) {
        self.declip.run(x, &s.clip);
        self.echo.run(x, reference, &s.echo);
        self.rumble.run(x, &s.rumble);
        self.hum.run(x, &s.hum, s.strength);
        self.spectral.run(x, s);
    }

    /// `shut` is about the moment `x` was recorded: that moment never comes out, however long the chain takes.
    pub fn run(&mut self, x: &mut Hop, reference: &Hop, s: &Sound, on: bool, shut: bool) {
        let mask = self.raw.len() - 1;
        for (i, v) in x.iter_mut().enumerate() { if !v.is_finite() { *v = 0.0; } self.raw[(self.raw_at + i) & mask] = *v; }

        self.front(x, reference, s);
        self.back(x, s);

        let d = self.delay();
        for i in 0..HOP { self.original[i] = self.raw[(self.raw_at + i + self.raw.len() - d) & mask]; }
        self.raw_at = (self.raw_at + HOP) & mask;
        self.wet.step(on as u8 as f32);
        for (i, v) in x.iter_mut().enumerate() {
            // A broken number must never reach a call.
            if !v.is_finite() { *v = 0.0; }
            let w = self.wet.at(i);
            *v = self.original[i] + (*v - self.original[i]) * w;
        }
        self.shutter.run(x, shut, d);
        self.leveler.measure(x);
        self.report(x);
    }

    /// The fast half: level, tone and voice.
    pub fn back(&mut self, x: &mut Hop, s: &Sound) {
        let k = s.strength;
        let mut scaled = [0f32; HOP];
        for (a, b) in scaled.iter_mut().zip(x.iter()) { *a = b * 32768.0; }
        let v = self.vad.process_frame(&mut self.vad_out, &scaled);
        self.speech = v.max(self.speech * 0.8);
        let v = self.speech;

        self.pops.run(x, s.pops.on, s.pops.amount * k, s.pops.freq);
        self.gate.run(x, v, s.noise.on && s.noise.amount * k > 0.6, &s.focus, k);
        self.gain.run(x, v, &s.auto_gain);
        self.tone.run(x, v, &s.auto_tone, k);
        self.eq.run(x, &s.eq);
        self.detail.run(x, &s.detail, k);
        self.deess.run(x, s.de_ess.on, s.de_ess.amount * k, s.de_ess.freq);
        self.voice.run(x, &s.voice, &s.in_tune);
        self.comp.run(x, &s.compressor, k);
        self.leveler.run(x, v, &s.loudness);
        self.effect.run(x, &s.effect);
        self.boost.step(if s.boost.on { s.boost.gain } else { 0.0 });
        self.limiter.run(x, &mut self.boost, &s.limiter);
    }

    fn report(&mut self, x: &Hop) {
        self.before.push(&self.original); self.after.push(x);
        self.tick += 1;
        let delay = self.delay();
        let r = &mut self.read;
        r.noise = self.spectral.noise_db; r.room = self.spectral.room_db; r.echo = self.echo.db;
        r.hum = self.hum.found; r.pops = self.pops.db; r.clip = self.declip.repaired.max(r.clip * 0.95); r.focus = self.gate.db;
        r.auto_gain = self.gain.gain_db; r.shout = self.gain.shout_db; r.loudness = self.leveler.gain_db;
        r.compressor = self.comp.db; r.limiter = self.limiter.db; r.de_ess = self.deess.db;
        r.lufs = self.leveler.lufs; r.speech_level = self.gain.level; r.vad = self.speech; r.loading = self.spectral.loading();
        r.pitch_in = self.voice.heard; r.pitch_out = self.voice.made;
        r.curve = self.tone.curve; r.problem.clone_from(&self.spectral.error);
        r.delay_ms = (delay + HOP) as f32 / 48.0;
        if self.tick % 3 == 0 {
            for (a, out) in [(&mut self.before, &mut self.read.before), (&mut self.after, &mut self.read.after)] {
                a.update();
                // 60 Hz to 18 kHz, evenly spaced to the ear.
                for (i, o) in out.iter_mut().enumerate() {
                    let f = |i: f32| 60.0 * 300f32.powf(i / VIEW as f32);
                    let v = pow_db(a.band(f(i as f32), f(i as f32 + 1.0))).max(-100.0);
                    *o = if v > *o { v } else { *o + (v - *o) * 0.25 };
                }
            }
        }
    }
}
