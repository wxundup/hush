//! Noise and room removal. The neural model and the reverb suppressor share one
//! 20 ms / 10 ms short-time transform, so cleaning the room adds no delay on top of the noise model.
use crate::{dsp::*, settings::*};
use anyhow::{Context, Result, anyhow};
use nnnoiseless::DenoiseState;
use ort::{session::{Session, builder::GraphOptimizationLevel}, value::TensorRef};
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::{Complex32, Complex64}};
use std::{collections::VecDeque, sync::{Arc, OnceLock, mpsc}};

const N: usize = 2 * HOP;
const BINS: usize = HOP + 1;
/// The DPDFNet models look 40 ms ahead before they decide what is speech.
const LOOKAHEAD: usize = 4;

static BEST: &[u8] = include_bytes!("../models/dpdfnet8_48khz_hr.onnx");
static LIGHT: &[u8] = include_bytes!("../models/dpdfnet2_48khz_hr.onnx");

/// One shared ONNX runtime for the whole process, with its usage reporting switched off.
pub fn runtime() -> Result<&'static ort::environment::Environment> {
    static ENV: OnceLock<std::result::Result<ort::environment::Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| ort::init().with_name("hush").with_telemetry(false).build().map_err(|e| e.to_string())).as_ref().map_err(|e| anyhow!("{e}"))
}

pub struct Dpdf { session: Session, state: Vec<f32>, spec: Vec<f32>, past: VecDeque<Vec<Complex32>>, names: [String; 2] }

impl Dpdf {
    pub fn load(engine: NoiseEngine) -> Result<Self> {
        let bytes = if engine == NoiseEngine::Light { LIGHT } else { BEST };
        let e = |e: ort::Error<_>| anyhow!("{e}");
        let session = Session::builder(runtime()?)?
            .with_intra_threads(1).map_err(e)?.with_inter_threads(1).map_err(e)?
            .with_optimization_level(GraphOptimizationLevel::Level3).map_err(e)?
            .commit_from_memory(bytes)?;
        let list = |k: &str| -> Result<Vec<f32>> {
            let raw = session.metadata()?.custom(k).with_context(|| format!("model has no {k}"))?;
            Ok(raw.split(',').map(|v| v.trim().parse::<f32>()).collect::<Result<_, _>>()?)
        };
        let mut state = vec![0.0; list("state_size")?[0] as usize];
        let (erb, spec) = (list("erb_norm_init")?, list("spec_norm_init")?);
        state[..erb.len()].copy_from_slice(&erb);
        state[erb.len()..erb.len() + spec.len()].copy_from_slice(&spec);
        let names = [session.inputs()[0].name().to_string(), session.inputs()[1].name().to_string()];
        let mut m = Self { session, state, spec: vec![0.0; BINS * 2], past: (0..=LOOKAHEAD).map(|_| vec![Complex32::default(); BINS]).collect(), names };
        // The first run allocates; do it here instead of on the audio thread.
        let keep = m.state.clone();
        m.infer(&mut vec![Complex32::default(); BINS], 0.0)?;
        m.state = keep;
        Ok(m)
    }
    /// Replaces `x` with the cleaned spectrum plus `dry` of the original, both 40 ms late.
    fn infer(&mut self, x: &mut [Complex32], dry: f32) -> Result<()> {
        for (s, c) in self.spec.chunks_exact_mut(2).zip(x.iter()) { s[0] = c.re; s[1] = c.im; }
        let out = self.session.run(ort::inputs![
            self.names[0].as_str() => TensorRef::from_array_view(([1usize, 1, BINS, 2], &self.spec[..]))?,
            self.names[1].as_str() => TensorRef::from_array_view(([self.state.len()], &self.state[..]))?,
        ])?;
        let clean = out[0].try_extract_tensor::<f32>()?.1;
        let state = out[1].try_extract_tensor::<f32>()?.1;
        let mut slot = self.past.pop_front().unwrap();
        slot.copy_from_slice(x);
        self.past.push_back(slot);
        for (i, c) in x.iter_mut().enumerate() { *c = Complex32::new(clean[2 * i], clean[2 * i + 1]) * (1.0 - dry) + self.past[0][i] * dry; }
        self.state.copy_from_slice(state);
        Ok(())
    }
}

pub enum Model { Neural(NoiseEngine, Box<Dpdf>), Rnn { st: Box<DenoiseState<'static>>, dry: [f32; HOP] } }
impl Model {
    pub fn load(e: NoiseEngine) -> Result<Self> {
        Ok(match e {
            NoiseEngine::Fast => Model::Rnn { st: DenoiseState::new(), dry: [0.0; HOP] },
            _ => Model::Neural(e, Box::new(Dpdf::load(e)?)),
        })
    }
    pub fn kind(&self) -> NoiseEngine { match self { Model::Neural(e, _) => *e, _ => NoiseEngine::Fast } }
}

const TAPS: usize = 12;
const DLY: usize = 6;
/// Weighted prediction error dereverberation, updated every hop. It learns how this room smears each
/// frequency and subtracts that prediction. Being linear, it cannot make speech warble.
struct RoomModel { past: Vec<[Complex64; TAPS + DLY]>, at: usize, inv: Vec<[[Complex64; TAPS]; TAPS]>, taps: Vec<[Complex64; TAPS]>, lam: Vec<[f64; 3]> }
impl RoomModel {
    fn eye() -> [[Complex64; TAPS]; TAPS] { let mut m = [[Complex64::default(); TAPS]; TAPS]; for (i, r) in m.iter_mut().enumerate() { r[i].re = 1.0; } m }
    fn new() -> Self { Self { past: vec![Default::default(); BINS], at: 0, inv: vec![Self::eye(); BINS], taps: vec![Default::default(); BINS], lam: vec![[1e-3; 3]; BINS] } }
    /// `gap` is how many hops of early sound to keep: early reflections make a voice fuller, late ones muddy it.
    fn run(&mut self, x: &mut [Complex32], amount: f32, gap: usize) {
        const FORGET: f64 = 0.998;
        const LEN: usize = TAPS + DLY;
        for k in 1..BINS - 1 {
            let now = Complex64::new(x[k].re as f64, x[k].im as f64);
            let mut u = [Complex64::default(); TAPS];
            for (i, v) in u.iter_mut().enumerate() { *v = self.past[k][(self.at + LEN - gap - i) % LEN]; }
            let (r, g) = (&mut self.inv[k], &mut self.taps[k]);
            let pred: Complex64 = g.iter().zip(&u).map(|(g, u)| g.conj() * u).sum();
            let d = now - pred;
            self.lam[k] = [self.lam[k][1], self.lam[k][2], d.norm_sqr().min(now.norm_sqr())];
            let lam = self.lam[k].iter().sum::<f64>() / 3.0 + 1e-6;
            let mut ru = [Complex64::default(); TAPS];
            for (o, row) in ru.iter_mut().zip(r.iter()) { *o = row.iter().zip(&u).map(|(a, b)| a * b).sum(); }
            let den = FORGET * lam + u.iter().zip(&ru).map(|(a, b)| (a.conj() * b).re).sum::<f64>();
            let dc = d.conj();
            for i in 0..TAPS {
                let gain = ru[i] / den;
                g[i] += gain * dc;
                // The matrix is Hermitian: compute one half, mirror the other, and it cannot drift apart.
                for j in i..TAPS { let v = (r[i][j] - gain * ru[j].conj()) / FORGET; r[i][j] = v; r[j][i] = v.conj(); }
                r[i][i].im = 0.0;
            }
            if !(r[0][0].re.is_finite() && r[0][0].re > 0.0 && r[0][0].re < 1e9) { *r = Self::eye(); *g = Default::default(); }
            self.past[k][self.at] = now;
            // The prediction may only ever remove energy.
            if d.norm_sqr() < now.norm_sqr() { let y = now - pred * amount as f64; x[k] = Complex32::new(y.re as f32, y.im as f32); }
        }
        self.at = (self.at + 1) % LEN;
    }
}

/// Turns down the tail that is left. It measures how closely each fall in level follows the room's
/// decay, so a dry voice is left alone even with the slider all the way up.
struct Tail { hist: VecDeque<Vec<f32>>, smooth: Vec<f32>, gain: Vec<f32>, raw: Vec<f32>, share: Vec<f32> }
impl Tail {
    fn new() -> Self { Self { hist: (0..10).map(|_| vec![0.0; BINS]).collect(), smooth: vec![0.0; BINS], gain: vec![1.0; BINS], raw: vec![1.0; BINS], share: vec![0.0; BINS] } }
    fn run(&mut self, x: &mut [Complex32], s: &Room, a: f32) {
        let lag = (s.early / 10.0).round().clamp(2.0, 9.0) as usize;
        let floor = lin(-24.0 * a);
        let mut slot = self.hist.pop_back().unwrap();
        for k in 0..BINS {
            let p = x[k].norm_sqr();
            self.smooth[k] = 0.6 * self.smooth[k] + 0.4 * p;
            // High frequencies die away faster in every normal room.
            let t60 = s.decay * (1.15 - 0.55 * (k as f32 / 200.0).min(1.0));
            let late = 10f32.powf(-6.0 * lag as f32 * 0.01 / t60) * self.hist[lag - 1][k];
            // Between words the level falls to exactly what the room holds. Tracking the low end of
            // that ratio says how much of the prediction is real.
            if late > 1e-5 {
                let ratio = (self.smooth[k] / late).min(1.5);
                self.share[k] += if ratio < self.share[k] { (ratio - self.share[k]) * 0.08 } else { (ratio - self.share[k]) * 0.012 };
            }
            let l = late * ((self.share[k] - 0.4) / 0.6).clamp(0.0, 1.0);
            self.raw[k] = (1.0 - (0.5 + 1.2 * a) * l / (0.5 * p + 0.5 * self.smooth[k] + 1e-12)).max(floor * floor).sqrt();
        }
        for k in 0..BINS {
            let g = (self.raw[k.saturating_sub(1)] + 2.0 * self.raw[k] + self.raw[(k + 1).min(BINS - 1)]) * 0.25;
            let c = if g > self.gain[k] { 0.8 } else { 0.5 };
            self.gain[k] += (g - self.gain[k]) * c;
            x[k] *= self.gain[k];
        }
        slot.copy_from_slice(&self.smooth);
        self.hist.push_front(slot);
    }
}

pub struct Spectral {
    fwd: Arc<dyn RealToComplex<f32>>, inv: Arc<dyn ComplexToReal<f32>>,
    window: Vec<f32>, input: Vec<f32>, overlap: Vec<f32>, time: Vec<f32>, spec: Vec<Complex32>, scratch: Vec<Complex32>,
    model: Option<Model>, loading: Option<(NoiseEngine, mpsc::Receiver<Result<Model>>)>, failed: Option<NoiseEngine>,
    /// Offline rendering waits for models; the live thread never does.
    pub wait: bool,
    model_room: RoomModel, tail_cut: Tail, room: Glide, transform: bool, dry: Glide,
    fade: f32, warm: u32, tail: VecDeque<f32>,
    pub noise_db: f32, pub room_db: f32, pub error: Option<String>,
}

impl Spectral {
    pub fn new(wait: bool) -> Self {
        let mut p = RealFftPlanner::new();
        let (fwd, inv) = (p.plan_fft_forward(N), p.plan_fft_inverse(N));
        let window = (0..N).map(|i| { let s = (std::f32::consts::PI * (i as f32 + 0.5) / N as f32).sin(); (std::f32::consts::FRAC_PI_2 * s * s).sin() }).collect();
        let scratch = vec![Complex32::default(); fwd.get_scratch_len().max(inv.get_scratch_len())];
        Self { fwd, inv, window, input: vec![0.0; N], overlap: vec![0.0; HOP], time: vec![0.0; N], spec: vec![Complex32::default(); BINS], scratch,
            model: None, loading: None, failed: None, wait, model_room: RoomModel::new(), tail_cut: Tail::new(), room: Glide::new(0.0), transform: false, dry: Glide::new(0.0),
            fade: 1.0, warm: 0, tail: VecDeque::new(), noise_db: 0.0, room_db: 0.0, error: None }
    }

    /// Delay in samples of the current route, not counting the 10 ms hop itself.
    pub fn delay(&self) -> usize {
        let m = match &self.model { Some(Model::Neural(..)) => LOOKAHEAD * HOP, Some(Model::Rnn { .. }) => HOP, None => 0 };
        m + if self.transform { HOP } else { 0 }
    }
    pub fn loading(&self) -> bool { self.loading.is_some() }

    pub fn run(&mut self, x: &mut Hop, s: &Sound) {
        self.route(s);
        let before = power(x);
        // A higher amount leaves exponentially less of the original underneath.
        self.dry.step((1.0 - s.noise.amount * s.strength).powi(2));
        if let Some(Model::Rnn { st, dry }) = &mut self.model {
            let (mut i, mut o) = ([0f32; HOP], [0f32; HOP]);
            for (a, b) in i.iter_mut().zip(x.iter()) { *a = b * 32768.0; }
            st.process_frame(&mut o, &i);
            for k in 0..HOP { let d = std::mem::replace(&mut dry[k], x[k]); let g = self.dry.at(k); x[k] = o[k] / 32768.0 * (1.0 - g) + d * g; }
        }
        if self.transform {
            self.input.copy_within(HOP.., 0);
            self.input[HOP..].copy_from_slice(x);
            for ((t, i), w) in self.time.iter_mut().zip(&self.input).zip(&self.window) { *t = i * w; }
            let _ = self.fwd.process_with_scratch(&mut self.time, &mut self.spec, &mut self.scratch);
            let energy = |x: &[Complex32]| x.iter().map(|c| c.norm_sqr()).sum::<f32>() + 1e-9;
            self.room.step(if s.room.on { s.room.amount * s.strength } else { 0.0 });
            let a = self.room.v;
            let e0 = energy(&self.spec);
            if a > 0.0 { self.model_room.run(&mut self.spec, (a * 1.7).min(1.0), (s.room.early / 10.0).round().clamp(2.0, DLY as f32) as usize); }
            let linear = pow_db(energy(&self.spec) / e0);
            if let Some(Model::Neural(_, m)) = &mut self.model
                && let Err(e) = m.infer(&mut self.spec, self.dry.v) { self.error = Some(format!("Noise removal stopped: {e}")); self.failed = Some(s.noise.engine); self.model = None; }
            let e1 = energy(&self.spec);
            // Measured on simulated rooms: this second pass makes gaps drier but costs voice quality,
            // so it only joins in on the last part of the slider.
            let hard = (a - 0.6).max(0.0) * 1.5;
            if hard > 0.0 { self.tail_cut.run(&mut self.spec, &s.room, hard); }
            let cut = if a > 0.0 && e0 > 1e-2 { linear + pow_db(energy(&self.spec) / e1) } else { 0.0 };
            self.room_db += (cut.max(-40.0) - self.room_db) * 0.15;
            self.spec[0].im = 0.0; self.spec[BINS - 1].im = 0.0;
            let _ = self.inv.process_with_scratch(&mut self.spec, &mut self.time, &mut self.scratch);
            for k in 0..HOP {
                x[k] = self.overlap[k] + self.time[k] * self.window[k] / N as f32;
                self.overlap[k] = self.time[HOP + k] * self.window[HOP + k] / N as f32;
            }
        } else { self.room_db = 0.0; }
        // Compare against the input that produced this output, not the one still in flight.
        self.tail.push_back(before);
        while self.tail.len() > self.delay() / HOP + 1 { self.tail.pop_front(); }
        let red = if self.model.is_some() { pow_db((power(x) + 1e-10) / (self.tail[0] + 1e-10)) - self.room_db } else { 0.0 };
        self.noise_db += (red.min(0.0) - self.noise_db) * 0.25;
        // Route changes shift the signal in time, so hide them behind a very short dip.
        let to = if self.warm > 0 { self.warm -= 1; 0.0 } else { 1.0 };
        let from = self.fade;
        if from != 1.0 || to != 1.0 {
            for (i, v) in x.iter_mut().enumerate() { *v *= from + (to - from) * i as f32 / HOP as f32; }
            self.fade = to;
        }
    }

    fn route(&mut self, s: &Sound) {
        let want = s.noise.on.then_some(s.noise.engine);
        if self.failed.is_some() && self.failed != want { self.failed = None; self.error = None; }
        if let Some((e, rx)) = &self.loading {
            let e = *e;
            let got = if self.wait { rx.recv().ok() } else { rx.try_recv().ok() };
            if let Some(r) = got {
                self.loading = None;
                match r {
                    Ok(m) if want == Some(e) => { self.model = Some(m); self.reset(); }
                    Ok(_) => {}
                    Err(err) => { self.error = Some(format!("Could not load noise removal: {err}")); self.failed = Some(e); }
                }
            }
        }
        let have = self.model.as_ref().map(|m| m.kind());
        if want != have && self.loading.is_none() {
            match want {
                None => { self.model = None; self.reset(); }
                Some(e) if self.failed != Some(e) => {
                    let (tx, rx) = mpsc::channel();
                    std::thread::spawn(move || { let _ = tx.send(Model::load(e)); });
                    self.loading = Some((e, rx));
                    if self.wait { self.route(s); }
                }
                _ => {}
            }
        }
        let t = matches!(self.model, Some(Model::Neural(..))) || s.room.on;
        if t != self.transform { self.transform = t; self.reset(); }
    }

    fn reset(&mut self) {
        self.input.fill(0.0); self.overlap.fill(0.0);
        self.warm = if self.wait { 0 } else { (self.delay() / HOP) as u32 + 2 };
        self.tail.clear();
    }
}
