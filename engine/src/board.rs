//! Soundboard, short signals for your own ears, and recording what other people hear.
use crate::{dsp::*, level::PeakLimiter, settings::Limiter};
use anyhow::{Context, Result, bail};
use parking_lot::Mutex;
use rtrb::{Consumer, Producer, RingBuffer};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, AtomicU32, Ordering::*}}, thread, time::Duration};

pub const REPLAY_SECONDS: usize = 30;
const FADE: usize = 480;

struct Playing { id: String, data: Arc<Vec<i16>>, pos: usize, gain: f32, leave: Option<usize>, mine: bool }

#[derive(Clone, Copy, PartialEq)]
pub enum Cue { Muted, Unmuted, StillMuted }

#[derive(Default)]
pub struct Board {
    clips: Mutex<HashMap<String, Arc<Vec<i16>>>>, now: Mutex<Vec<Playing>>,
    /// Whether you hear the sounds too, and whether your headphones are ready for them.
    pub hear: AtomicBool, pub ready: AtomicBool,
    volume: AtomicU32, busy: AtomicU32,
    tape: Mutex<Tape>, file: Mutex<Option<Writer>>,
}
#[derive(Default)]
struct Tape { buf: Vec<f32>, at: usize, full: bool }
/// The last step before other people: mute, and keeping voice and sounds together under the ceiling.
pub struct Out { limit: PeakLimiter, open: f32 }
impl Out {
    pub const DELAY: usize = PeakLimiter::DELAY;
    pub fn new() -> Self { Self { limit: PeakLimiter::new(), open: 0.0 } }
}
pub struct Writer { to: Producer<f32>, stop: Arc<AtomicBool>, late: bool, path: PathBuf, failed: Arc<Mutex<Option<String>>>, samples: u64, join: Option<thread::JoinHandle<()>> }

impl Board {
    pub fn set(&self, id: &str, data: Vec<i16>) { self.clips.lock().insert(id.into(), Arc::new(data)); }
    pub fn remove(&self, id: &str) { self.stop(Some(id)); self.clips.lock().remove(id); }
    pub fn has(&self, id: &str) -> bool { self.clips.lock().contains_key(id) }
    pub fn set_volume(&self, d: f32) { self.volume.store(d.clamp(-40.0, 12.0).to_bits(), Relaxed); }
    /// Starts a sound, or stops it if it is already playing.
    pub fn play(&self, id: &str, gain: f32) {
        let Some(data) = self.clips.lock().get(id).cloned() else { return };
        let mut now = self.now.lock();
        if let Some(p) = now.iter_mut().find(|p| p.id == id && p.leave.is_none()) { p.leave = Some(FADE); return; }
        if now.len() < 16 { now.push(Playing { id: id.into(), data, pos: 0, gain: lin(gain.clamp(-40.0, 12.0)), leave: None, mine: false }); }
    }
    pub fn stop(&self, id: Option<&str>) { for p in self.now.lock().iter_mut() { if !p.mine && p.leave.is_none() && id.is_none_or(|i| i == p.id) { p.leave = Some(FADE); } } }
    pub fn set_gain(&self, id: &str, gain: f32) { for p in self.now.lock().iter_mut() { if p.id == id { p.gain = lin(gain.clamp(-40.0, 12.0)); } } }
    pub fn playing(&self) -> Vec<(String, f32)> { self.now.lock().iter().filter(|p| !p.mine).map(|p| (p.id.clone(), p.pos as f32 / p.data.len().max(1) as f32)).collect() }
    pub fn cue(&self, c: Cue) {
        // Two soft notes: up when you are live, down when you are not.
        let notes: &[f32] = match c { Cue::Unmuted => &[440.0, 660.0], Cue::Muted => &[660.0, 440.0], Cue::StillMuted => &[330.0, 330.0, 330.0] };
        let len = 4320; let mut data = Vec::with_capacity(len * notes.len());
        for f in notes { for i in 0..len { let t = i as f32 / len as f32; data.push(((std::f32::consts::TAU * f * i as f32 / SR).sin() * (t * 12.0).min(1.0) * (1.0 - t).powi(2) * 0.16 * 32767.0) as i16); } }
        let mut now = self.now.lock(); now.retain(|p| !p.mine);
        now.push(Playing { id: String::new(), data: Arc::new(data), pos: 0, gain: 1.0, leave: None, mine: true });
    }
    /// True while your headphones have something to play, and for a while after so the next one starts at once.
    pub fn wanted(&self) -> bool { self.busy.load(Relaxed) > 0 }

    /// Adds sounds to what others hear, and fills `me` with what you should hear of them.
    pub fn mix(&self, others: &mut Hop, me: &mut Hop, out: &mut Out, ceiling: f32, mute: bool) {
        *me = [0.0; HOP];
        let mut now = self.now.lock();
        let volume = lin(f32::from_bits(self.volume.load(Relaxed)));
        let hear = self.hear.load(Relaxed);
        if now.iter().any(|p| p.mine || hear) { self.busy.store(500, Relaxed); } else { let _ = self.busy.try_update(Relaxed, Relaxed, |b| b.checked_sub(1)); }
        for p in now.iter_mut() {
            if p.mine && !self.ready.load(Relaxed) { continue; }
            let g = p.gain / 32767.0 * if p.mine { 1.0 } else { volume };
            for i in 0..HOP {
                let Some(&v) = p.data.get(p.pos) else { break }; p.pos += 1;
                let fade = match &mut p.leave { Some(0) => { p.pos = p.data.len(); break } Some(n) => { *n -= 1; *n as f32 / FADE as f32 } None => 1.0 };
                let v = v as f32 * g * fade;
                if !p.mine { others[i] += v; }
                if p.mine || hear { me[i] += v; }
            }
        }
        now.retain(|p| p.pos < p.data.len()); drop(now);
        // Muting comes before the limiter, so nothing from a muted moment waits inside it.
        let end = !mute as u8 as f32;
        for (i, v) in others.iter_mut().enumerate() { *v *= out.open + (end - out.open) * (i + 1) as f32 / HOP as f32; }
        out.open = end;
        out.limit.run(others, &mut Glide::new(0.0), &Limiter { ceiling, release: 90.0 });
        for v in me.iter_mut() { *v = v.clamp(-0.9, 0.9); }
    }

    /// Remembers the last half minute, and passes it on to the file being recorded.
    pub fn keep(&self, x: &Hop) {
        let mut t = self.tape.lock();
        if t.buf.is_empty() { t.buf = vec![0.0; 48_000 * REPLAY_SECONDS]; }
        let at = t.at; t.buf[at..at + HOP].copy_from_slice(x);
        t.at = (at + HOP) % t.buf.len(); t.full |= t.at == 0; drop(t);
        if let Some(w) = &mut *self.file.lock() {
            // A gap in the middle would go unnoticed, so end the file there and say so.
            w.late |= w.to.slots() < HOP;
            if !w.late { for v in x { let _ = w.to.push(*v); } w.samples += HOP as u64; }
        }
    }
    pub fn save_last(&self, path: &Path) -> Result<()> {
        let x = { let t = self.tape.lock(); let mut x = if t.full { t.buf[t.at..].to_vec() } else { vec![] }; x.extend_from_slice(&t.buf[..t.at]); x };
        if x.len() < 48_000 { bail!("There is nothing to save yet."); }
        let mut w = create(path)?; for v in x { w.write_sample(int24(v))?; } w.finalize()?; Ok(())
    }
    pub fn start_file(&self, path: PathBuf) -> Result<()> {
        let mut f = self.file.lock(); if f.is_some() { bail!("Hush is already recording."); }
        let w = create(&path)?;
        let (to, rx) = RingBuffer::new(48_000 * 30); let stop: Arc<AtomicBool> = Default::default(); let failed: Arc<Mutex<Option<String>>> = Default::default();
        let (s, e) = (stop.clone(), failed.clone());
        let join = thread::Builder::new().name("hush-record".into()).spawn(move || if let Err(err) = write(w, rx, &s) { *e.lock() = Some(format!("Recording stopped: {err}")); })?;
        *f = Some(Writer { to, stop, late: false, path, failed, samples: 0, join: Some(join) }); Ok(())
    }
    /// Seconds recorded so far, or `None` when not recording.
    pub fn recorded(&self) -> Option<f32> { self.file.lock().as_ref().map(|w| w.samples as f32 / SR) }
    pub fn file_failed(&self) -> bool { self.file.lock().as_ref().is_some_and(|w| w.late || w.failed.lock().is_some()) }
    pub fn stop_file(&self) -> Option<Result<PathBuf>> {
        let mut w = self.file.lock().take()?; w.stop.store(true, Relaxed);
        if let Some(j) = w.join.take() { let _ = j.join(); }
        Some(match w.failed.lock().take() { Some(e) => Err(anyhow::anyhow!(e)), None if w.late => Err(anyhow::anyhow!("Recording stopped because the disk could not keep up. Everything before that is saved.")), None => Ok(w.path.clone()) })
    }
}

pub const SPEC: hound::WavSpec = hound::WavSpec { channels: 1, sample_rate: 48_000, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
/// Never writes over a file that is already there.
fn create(path: &Path) -> Result<hound::WavWriter<std::io::BufWriter<std::fs::File>>> {
    let f = std::fs::File::options().write(true).create_new(true).open(path).with_context(|| format!("Hush could not make {}", path.display()))?;
    Ok(hound::WavWriter::new(std::io::BufWriter::new(f), SPEC)?)
}
pub fn int24(v: f32) -> i32 { (v.clamp(-1.0, 1.0) * 8_388_607.0) as i32 }
fn write(mut w: hound::WavWriter<std::io::BufWriter<std::fs::File>>, mut rx: Consumer<f32>, stop: &AtomicBool) -> Result<()> {
    let mut n = 0u32;
    loop {
        // Read the flag first: everything pushed before it was set still gets written.
        let last = stop.load(Relaxed);
        while let Ok(v) = rx.pop() { w.write_sample(int24(v))?; }
        if last { w.finalize()?; return Ok(()); }
        // The file stays playable even if the computer loses power.
        n += 1; if n % 10 == 0 { w.flush()?; }
        thread::sleep(Duration::from_millis(100));
    }
}
