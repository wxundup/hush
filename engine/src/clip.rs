//! Reads sound out of files of any common kind, as the 48 kHz mono the engine speaks.
use crate::dsp::*;
use anyhow::{Result, bail};
use std::{io::{Read, Seek}, path::Path, sync::LazyLock};
use symphonia::core::{audio::SampleBuffer, codecs::{CodecRegistry, DecoderOptions}, errors::Error, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};

pub const MAX_SECONDS: usize = 300;
/// Talking level of the average preset, so sounds sit next to your voice instead of on top of it.
const LOUDNESS: f32 = -20.0;
const KINDS: &str = "Hush can open MP3, WAV, OGG, OPUS, FLAC, M4A, AAC, AIFF, MP4, MOV, MKV and WEBM files.";
const DAMAGED: &str = "This file is damaged or was cut short, and Hush cannot open it.";
/// Voice messages from WhatsApp, Telegram and Discord are Opus, which Symphonia only unpacks.
static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| { let mut r = CodecRegistry::new(); symphonia::default::register_enabled_codecs(&mut r); r.register_all::<symphonia_adapter_libopus::OpusDecoder>(); r });

/// Hands over the sound piece by piece, so an hour of it never has to fit in memory. `progress` runs from 0 to 1.
/// Returns whether the file was whole. One that was cut short, by a crash or a broken download, still gives what it has.
pub fn decode(path: &Path, sink: &mut dyn FnMut(&[f32]) -> Result<()>, progress: &dyn Fn(f32)) -> Result<bool> {
    // The decoders panic on some damaged files, and that must not take the rest of Hush along.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(path, sink, progress))).unwrap_or_else(|_| bail!("{DAMAGED}"))
}
fn read(path: &Path, sink: &mut dyn FnMut(&[f32]) -> Result<()>, progress: &dyn Fn(f32)) -> Result<bool> {
    let mut file = std::fs::File::open(path)?;
    // These state the exact length of their sound. An MP3's can be a guess, and an MKV's belongs to the picture.
    let mut head = [0u8; 12]; let _ = file.read_exact(&mut head); file.rewind()?; let exact = &head[..4] == b"RIFF" || &head[..4] == b"FORM" || &head[..4] == b"fLaC" || &head[4..8] == b"ftyp";
    let mut hint = Hint::new(); if let Some(e) = path.extension().and_then(|e| e.to_str()) { hint.with_extension(e); }
    let Ok(probe) = symphonia::default::get_probe().format(&hint, MediaSourceStream::new(Box::new(file), Default::default()), &FormatOptions::default(), &MetadataOptions::default()) else { bail!("{}", if exact || head[..4] == [0x1a, 0x45, 0xdf, 0xa3] { DAMAGED } else { KINDS }) };
    let mut format = probe.format;
    // In a video the first track is usually the picture.
    let Some((id, params, mut dec)) = format.tracks().iter().find_map(|t| Some((t.id, t.codec_params.clone(), CODECS.make(&t.codec_params, &DecoderOptions::default()).ok()?))) else {
        if format.tracks().iter().all(|t| t.codec_params.sample_rate.is_none()) { bail!("There is no sound in this file.") } else { bail!("{KINDS}") }
    };
    let (mut mono, mut out, mut conv, mut any) = (Vec::<f32>::new(), Vec::<f32>::new(), None::<Resampler>, false); let mut end = 0u64; let broken;
    loop {
        let packet = match format.next_packet() { Ok(p) => p, Err(Error::IoError(e)) => { broken = e.kind() != std::io::ErrorKind::UnexpectedEof; break } Err(e) => { if !any { return Err(e.into()); } broken = true; break } };
        if packet.track_id() != id { continue; }
        end = end.max(packet.ts() + packet.dur());
        // One damaged packet is a tick, not a reason to refuse the file.
        let sound = match dec.decode(&packet) { Ok(s) => s, Err(Error::DecodeError(_)) => continue, Err(_) => { broken = true; break } };
        let spec = *sound.spec(); let ch = spec.channels.count().max(1);
        let mut b = SampleBuffer::<f32>::new(sound.capacity() as u64, spec); b.copy_interleaved_ref(sound);
        mono.clear(); mono.extend(b.samples().chunks_exact(ch).map(|f| f.iter().map(|v| tame(*v)).sum::<f32>() / ch as f32));
        if mono.is_empty() { continue; }
        any = true; out.clear(); conv.get_or_insert_with(|| Resampler::new(spec.rate)).push(&mono, &mut out); sink(&out)?;
        if let Some(n) = params.n_frames { progress((packet.ts() as f32 / n as f32).min(1.0)); }
    }
    let Some(mut c) = conv else { bail!("There is no sound in this file.") };
    out.clear(); c.finish(&mut out); sink(&out)?;
    // Programs that write a WAV without knowing its length yet state one near the 2 or 4 GB limit.
    let bytes = |n: u64| n * params.channels.map_or(1, |c| c.count() as u64) * params.bits_per_sample.unwrap_or(16) as u64 / 8;
    let missing = match (params.n_frames, params.time_base) { (Some(n), Some(t)) if exact && !(&head[..4] == b"RIFF" && bytes(n) > 0x7fff_0000) => { let t = t.calc_time(n.saturating_sub(end)); t.seconds as f64 + t.frac } _ => 0.0 };
    Ok(!broken && missing < 0.25)
}
/// Float files can hold values that are not numbers, or absurdly large ones. A single one would silence everything after it.
fn tame(v: f32) -> f32 { if v.is_finite() { v.clamp(-32.0, 32.0) } else { 0.0 } }

/// A short sound for the soundboard, at the same loudness as your voice.
pub fn load(path: &Path) -> Result<Vec<i16>> {
    let mut y = vec![];
    decode(path, &mut |x| { y.extend_from_slice(x); if y.len() > 48_000 * MAX_SECONDS { bail!("This sound is longer than {} minutes.", MAX_SECONDS / 60); } Ok(()) }, &|_| {})?;
    let g = level(&y);
    Ok(y.iter().map(|v| (v * g * 32767.0).clamp(-32767.0, 32767.0) as i16).collect())
}

fn level(x: &[f32]) -> f32 {
    let mut k = KWeight::default();
    let p: Vec<f32> = x.chunks(4800).map(|c| k.power(c)).collect();
    let top = p.iter().copied().fold(0f32, f32::max);
    // Pauses inside a clip should not make the rest of it louder.
    let loud: Vec<f32> = p.into_iter().filter(|v| *v > top * 0.01).collect();
    if loud.is_empty() { return 1.0; }
    let now = pow_db(loud.iter().sum::<f32>() / loud.len() as f32) - 0.691;
    lin((LOUDNESS - now).clamp(-40.0, 30.0)).min(0.89 / peak(x).max(1e-6))
}

pub fn to_48k(x: &[f32], rate: u32) -> Vec<f32> { let mut y = vec![]; let mut r = Resampler::new(rate); r.push(x, &mut y); r.finish(&mut y); y }

/// Any sample rate to 48 kHz. `buf` holds the input from sample `base` on.
struct Resampler { rate: u32, step: usize, phases: usize, half: usize, table: Vec<Vec<f32>>, buf: Vec<f32>, base: usize, total: usize, n: usize }
impl Resampler {
    fn new(rate: u32) -> Self {
        let g = { let (mut a, mut b) = (rate, 48_000); while b > 0 { (a, b) = (b, a % b); } a };
        let (step, phases) = ((rate / g) as usize, (48_000 / g) as usize);
        let cut = (48_000.0 / rate as f32).min(1.0) * 0.95; let half = (16.0 / cut).ceil() as usize;
        let table = (0..phases).map(|p| {
            let mut r: Vec<f32> = (0..half * 2).map(|i| {
                let d = i as f32 - (half - 1) as f32 - p as f32 / phases as f32; let a = std::f32::consts::PI * d * cut;
                (std::f32::consts::FRAC_PI_2 * d / half as f32).cos().max(0.0).powi(2) * if a.abs() < 1e-6 { 1.0 } else { a.sin() / a }
            }).collect();
            let s: f32 = r.iter().sum(); for v in &mut r { *v /= s; } r
        }).collect();
        Self { rate, step, phases, half, table, buf: vec![], base: 0, total: 0, n: 0 }
    }
    fn push(&mut self, x: &[f32], out: &mut Vec<f32>) {
        if self.rate == 48_000 { out.extend_from_slice(x); return; }
        self.buf.extend_from_slice(x); self.total += x.len();
        while self.n * self.step / self.phases + self.half < self.total { let v = self.next(); out.push(v); }
        let old = (self.n * self.step / self.phases + 1).saturating_sub(self.half + self.base).min(self.buf.len());
        self.buf.drain(..old); self.base += old;
    }
    fn finish(&mut self, out: &mut Vec<f32>) {
        let all = (self.total as u64 * 48_000 / self.rate as u64) as usize;
        while self.n < all { let v = self.next(); out.push(v); }
    }
    fn next(&mut self) -> f32 {
        let at = self.n * self.step; let (i, p) = (at / self.phases, at % self.phases); self.n += 1;
        self.table[p].iter().enumerate().map(|(k, c)| c * (i + k).checked_sub(self.half - 1 + self.base).and_then(|j| self.buf.get(j)).copied().unwrap_or(0.0)).sum()
    }
}
