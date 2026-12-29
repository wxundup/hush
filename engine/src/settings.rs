//! Every user-facing knob. The UI edits this struct as JSON; `sanitized` keeps
//! hand-edited or outdated files from ever reaching the audio thread out of range.
use serde::{Deserialize, Serialize};

macro_rules! module {
    ($(#[$m:meta])* $name:ident { $($f:ident : $t:ty = $d:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct $name { $(pub $f: $t),* }
        impl Default for $name { fn default() -> Self { Self { $($f: $d),* } } }
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoiseEngine { Best, Light, Fast }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EchoLevel { Gentle, Balanced, Strong }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mains { Auto, Hz50, Hz60 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Voicing { Natural, Broadcast, Clear, Warm }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Key { C, Cs, D, Ds, E, F, Fs, G, Gs, A, As, B }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scale { All, Major, Minor }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place { Phone, Radio, Hall, Robot }

// Clean up
module!(Noise { on: bool = true, amount: f32 = 0.92, engine: NoiseEngine = NoiseEngine::Best });
module!(Room { on: bool = true, amount: f32 = 0.5, decay: f32 = 0.45, early: f32 = 30.0 });
module!(SpeakerEcho { on: bool = false, level: EchoLevel = EchoLevel::Balanced });
module!(Hum { on: bool = true, amount: f32 = 0.8, mains: Mains = Mains::Auto, harmonics: f32 = 6.0 });
module!(Rumble { on: bool = true, freq: f32 = 75.0, slope: f32 = 24.0 });
module!(Pops { on: bool = true, amount: f32 = 0.6, freq: f32 = 130.0 });
module!(Clip { on: bool = true, sensitivity: f32 = 0.5 });
module!(Focus { on: bool = true, amount: f32 = 0.45, reject: f32 = 30.0, attack: f32 = 4.0, hold: f32 = 220.0, release: f32 = 260.0 });
// Level
module!(AutoGain { on: bool = true, target: f32 = -20.0, max_boost: f32 = 20.0, max_cut: f32 = 20.0, up_speed: f32 = 8.0, down_speed: f32 = 24.0, shout: bool = true, shout_margin: f32 = 14.0, hardware: bool = false });
module!(Loudness { on: bool = true, target: f32 = -18.0, range: f32 = 8.0, window: f32 = 8.0 });
module!(Boost { on: bool = false, gain: f32 = 6.0 });
module!(Compressor { on: bool = true, amount: f32 = 0.7, threshold: f32 = -24.0, ratio: f32 = 3.0, attack: f32 = 8.0, release: f32 = 140.0, knee: f32 = 8.0, makeup: f32 = 2.0 });
module!(Limiter { ceiling: f32 = -1.5, release: f32 = 90.0 });
// Tone
module!(AutoTone { on: bool = true, amount: f32 = 0.6, voicing: Voicing = Voicing::Broadcast, max_change: f32 = 9.0, speed: f32 = 6.0 });
module!(Detail { on: bool = false, amount: f32 = 0.35, freq: f32 = 6500.0 });
module!(DeEss { on: bool = true, amount: f32 = 0.5, freq: f32 = 6200.0 });
module!(Eq {
    on: bool = false,
    low_gain: f32 = 0.0, low_freq: f32 = 120.0,
    mud_gain: f32 = 0.0, mud_freq: f32 = 320.0, mud_width: f32 = 1.2,
    mid_gain: f32 = 0.0, mid_freq: f32 = 1000.0, mid_width: f32 = 1.0,
    presence_gain: f32 = 0.0, presence_freq: f32 = 3500.0, presence_width: f32 = 0.9,
    air_gain: f32 = 0.0, air_freq: f32 = 10000.0,
});

// Voice. Pitch and size are in semitones, liveliness multiplies how much the melody of speech moves.
module!(Voice { on: bool = false, pitch: f32 = -3.0, size: f32 = 0.0, lively: f32 = 1.0 });
module!(InTune { on: bool = false, amount: f32 = 1.0, speed: f32 = 40.0, key: Key = Key::C, scale: Scale = Scale::All });
module!(Effect { on: bool = false, kind: Place = Place::Phone, amount: f32 = 0.6 });

// The complete sound: what a preset stores.
module!(Sound {
    strength: f32 = 1.0,
    noise: Noise = Default::default(), room: Room = Default::default(),
    echo: SpeakerEcho = Default::default(), hum: Hum = Default::default(),
    rumble: Rumble = Default::default(), pops: Pops = Default::default(),
    clip: Clip = Default::default(), focus: Focus = Default::default(),
    auto_gain: AutoGain = Default::default(), loudness: Loudness = Default::default(),
    boost: Boost = Default::default(), compressor: Compressor = Default::default(),
    limiter: Limiter = Default::default(), auto_tone: AutoTone = Default::default(),
    detail: Detail = Default::default(), de_ess: DeEss = Default::default(), eq: Eq = Default::default(),
    voice: Voice = Default::default(), in_tune: InTune = Default::default(), effect: Effect = Default::default(),
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Channel { Mix, Left, Right }

// Devices are stored by Windows endpoint id; an empty string means "pick for me".
module!(Devices {
    input: String = String::new(),
    output: String = String::new(),
    monitor: String = String::new(),
    reference: String = String::new(),
    channel: Channel = Channel::Mix,
    raw_mode: bool = false,
    input_gain: f32 = 0.0,
    monitor_gain: f32 = -6.0,
    buffer: f32 = 20.0,
});

fn c(v: &mut f32, lo: f32, hi: f32) { *v = if v.is_finite() { v.clamp(lo, hi) } else { lo }; }

impl Sound {
    pub fn sanitized(mut self) -> Self {
        c(&mut self.strength, 0.0, 1.0);
        for a in [&mut self.noise.amount, &mut self.room.amount, &mut self.hum.amount, &mut self.pops.amount,
            &mut self.clip.sensitivity, &mut self.focus.amount, &mut self.compressor.amount,
            &mut self.auto_tone.amount, &mut self.detail.amount, &mut self.de_ess.amount,
            &mut self.in_tune.amount, &mut self.effect.amount] { c(a, 0.0, 1.0); }
        c(&mut self.voice.pitch, -12.0, 12.0); c(&mut self.voice.size, -6.0, 6.0); c(&mut self.voice.lively, 0.0, 2.0); c(&mut self.in_tune.speed, 1.0, 300.0);
        c(&mut self.room.decay, 0.15, 1.5); c(&mut self.room.early, 20.0, 60.0);
        c(&mut self.hum.harmonics, 1.0, 12.0);
        c(&mut self.rumble.freq, 20.0, 250.0); c(&mut self.rumble.slope, 12.0, 48.0);
        c(&mut self.pops.freq, 80.0, 250.0);
        c(&mut self.focus.reject, 6.0, 50.0); c(&mut self.focus.attack, 1.0, 50.0);
        c(&mut self.focus.hold, 20.0, 1000.0); c(&mut self.focus.release, 20.0, 1500.0);
        let a = &mut self.auto_gain;
        c(&mut a.target, -36.0, -10.0); c(&mut a.max_boost, 0.0, 40.0); c(&mut a.max_cut, 0.0, 40.0);
        c(&mut a.up_speed, 1.0, 40.0); c(&mut a.down_speed, 2.0, 80.0); c(&mut a.shout_margin, 6.0, 24.0);
        c(&mut self.loudness.target, -32.0, -10.0); c(&mut self.loudness.range, 1.0, 20.0); c(&mut self.loudness.window, 2.0, 30.0);
        c(&mut self.boost.gain, 0.0, 30.0);
        let k = &mut self.compressor;
        c(&mut k.threshold, -50.0, 0.0); c(&mut k.ratio, 1.0, 20.0); c(&mut k.attack, 0.5, 100.0);
        c(&mut k.release, 20.0, 1000.0); c(&mut k.knee, 0.0, 24.0); c(&mut k.makeup, 0.0, 18.0);
        c(&mut self.limiter.ceiling, -12.0, -0.1); c(&mut self.limiter.release, 10.0, 500.0);
        c(&mut self.auto_tone.max_change, 1.0, 15.0); c(&mut self.auto_tone.speed, 1.0, 30.0);
        c(&mut self.detail.freq, 4000.0, 10000.0); c(&mut self.de_ess.freq, 3500.0, 10000.0);
        let e = &mut self.eq;
        for g in [&mut e.low_gain, &mut e.mud_gain, &mut e.mid_gain, &mut e.presence_gain, &mut e.air_gain] { c(g, -15.0, 15.0); }
        for w in [&mut e.mud_width, &mut e.mid_width, &mut e.presence_width] { c(w, 0.3, 6.0); }
        c(&mut e.low_freq, 40.0, 400.0); c(&mut e.mud_freq, 120.0, 900.0); c(&mut e.mid_freq, 300.0, 4000.0);
        c(&mut e.presence_freq, 1500.0, 9000.0); c(&mut e.air_freq, 5000.0, 16000.0);
        self
    }
}

impl Devices {
    pub fn sanitized(mut self) -> Self {
        c(&mut self.input_gain, -24.0, 36.0); c(&mut self.monitor_gain, -40.0, 12.0); c(&mut self.buffer, 5.0, 100.0);
        self
    }
}

pub struct Preset { pub id: &'static str, pub name: &'static str, pub about: &'static str, pub sound: Sound }

pub fn factory_presets() -> Vec<Preset> {
    let p = |id, name, about, f: fn(&mut Sound)| { let mut sound = Sound::default(); f(&mut sound); Preset { id, name, about, sound } };
    vec![
        p("studio", "Studio", "Clean, full and even. The best starting point for most mics.", |_| {}),
        p("natural", "Natural", "Removes noise and leaves your voice alone.", |s| {
            s.noise.amount = 0.85; s.room.amount = 0.35; s.focus.amount = 0.25; s.auto_tone.voicing = Voicing::Natural; s.auto_tone.amount = 0.35;
            s.compressor.amount = 0.35; s.de_ess.amount = 0.3; s.loudness.target = -20.0;
        }),
        p("voicechat", "Voice chat", "Clear in Discord and games, with the shortest delay.", |s| {
            s.noise.engine = NoiseEngine::Fast; s.noise.amount = 0.95; s.room.on = false; s.focus.amount = 0.65; s.auto_tone.voicing = Voicing::Clear;
            s.compressor.amount = 0.8;
        }),
        p("stream", "Stream and podcast", "Dense, close and loud, like a radio voice.", |s| {
            s.room.amount = 0.6; s.auto_tone.amount = 0.8; s.compressor.amount = 0.9; s.compressor.ratio = 4.0; s.compressor.threshold = -26.0;
            s.loudness.target = -16.0; s.de_ess.amount = 0.65; s.focus.amount = 0.6;
        }),
        p("noisy", "Noisy room", "Fans, keyboards and people talking behind you.", |s| {
            s.noise.amount = 1.0; s.focus.amount = 0.85; s.focus.reject = 20.0; s.room.amount = 0.6; s.rumble.freq = 95.0; s.auto_gain.max_boost = 12.0;
        }),
        p("rescue", "Bad mic rescue", "For headsets, laptops and webcams that sound thin or muffled.", |s| {
            s.noise.amount = 1.0; s.room.amount = 0.7; s.auto_tone.amount = 0.9; s.auto_tone.max_change = 12.0; s.detail.on = true; s.detail.amount = 0.5;
            s.clip.sensitivity = 0.7; s.auto_gain.max_boost = 30.0; s.hum.amount = 1.0; s.compressor.amount = 0.8;
        }),
    ]
}
