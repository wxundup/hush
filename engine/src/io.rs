//! Windows audio devices: finding them, reading microphones, playing to outputs.
use crate::{dsp::*, resample::Follower, settings::{Channel, Devices}};
use anyhow::{Context, Result, anyhow};
use rtrb::{Consumer, Producer};
use serde::Serialize;
use std::{sync::{Arc, atomic::{AtomicBool, AtomicU32, Ordering::*}}, thread, time::Duration};
use wasapi::{AudioCaptureClient, AudioClient, AudioClientProperties, Device, DeviceEnumerator, Direction, Handle, SampleType, StreamMode, StreamOption, WaveFormat};
use windows::{Win32::{Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator}, System::Com::{CLSCTX_ALL, CoCreateInstance}}, core::HSTRING};

/// Output id that means Hush's own USB microphone instead of a Windows playback device.
pub const HUSH_MIC: &str = "hush";

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo { pub id: String, pub name: String, pub maker: String, pub kind: Kind, pub default: bool }
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind { Real, Virtual, Hush }
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct DeviceList { pub inputs: Vec<DeviceInfo>, pub outputs: Vec<DeviceInfo> }

fn kind(name: &str) -> Kind {
    let n = name.to_lowercase();
    if n.contains("(hush)") || n == "hush" { return Kind::Hush; }
    let fake = ["cable", "vb-audio", "voicemod", "voicemeeter", "virtual", "steam streaming", "nvidia broadcast", "krisp", "obs", "sonar", "stereo mix", "what u hear"];
    if fake.iter().any(|f| n.contains(f)) { Kind::Virtual } else { Kind::Real }
}

pub fn list() -> Result<DeviceList> {
    crate::com();
    let e = DeviceEnumerator::new()?;
    let get = |d: Direction| -> Result<Vec<DeviceInfo>> {
        let default = e.get_default_device(d).and_then(|d| d.get_id()).unwrap_or_default();
        let all = e.get_device_collection(d)?;
        let mut v = vec![];
        for i in 0..all.get_nbr_devices()? {
            // One broken driver must not hide every other device.
            let Ok(dev) = all.get_device_at_index(i) else { continue };
            let (Ok(id), Ok(full)) = (dev.get_id(), dev.get_friendlyname()) else { continue };
            // "Microphone (USB Mic)": the part in brackets is the name on the box.
            let (name, maker) = match full.split_once(" (") { Some((a, b)) if b.ends_with(')') => (b[..b.len() - 1].to_string(), a.to_string()), _ => (full.clone(), String::new()) };
            v.push(DeviceInfo { default: id == default, id, kind: kind(&full), name, maker });
        }
        // Two ends of one product share a name. Then the other half tells them apart.
        let names: Vec<String> = v.iter().map(|d: &DeviceInfo| d.name.clone()).collect();
        for d in &mut v { if !d.maker.is_empty() && names.iter().filter(|n| **n == d.name).count() > 1 { d.name = d.maker.clone(); } }
        Ok(v)
    };
    Ok(DeviceList { inputs: get(Direction::Capture)?, outputs: get(Direction::Render)? })
}

impl DeviceList {
    /// The chosen mic, or the best guess. Never one of the virtual ones by accident: that would feed Hush its own output.
    pub fn input(&self, id: &str) -> Option<&DeviceInfo> {
        let ok = |d: &&DeviceInfo| d.kind != Kind::Hush;
        if !id.is_empty() { return self.inputs.iter().filter(ok).find(|d| d.id == id); }
        let real = |d: &&DeviceInfo| d.kind == Kind::Real;
        self.inputs.iter().filter(real).find(|d| d.default).or_else(|| self.inputs.iter().find(real)).or_else(|| self.inputs.iter().find(ok))
    }
    pub fn cable(&self) -> Option<&DeviceInfo> {
        self.outputs.iter().find(|d| d.maker == "CABLE Input").or_else(|| self.outputs.iter().find(|d| d.kind == Kind::Virtual && (d.maker.contains("CABLE") || d.name.contains("VoiceMeeter"))))
    }
    pub fn speakers(&self, id: &str) -> Option<&DeviceInfo> {
        if !id.is_empty() { if let Some(d) = self.outputs.iter().find(|d| d.id == id) { return Some(d); } }
        let real = |d: &&DeviceInfo| d.kind == Kind::Real;
        self.outputs.iter().filter(real).find(|d| d.default).or_else(|| self.outputs.iter().find(real))
    }
}

fn open(id: &str) -> Result<Device> { crate::com(); Ok(DeviceEnumerator::new()?.get_device(id)?) }
fn float(ch: usize) -> WaveFormat { WaveFormat::new(32, 32, SampleType::Float, SR as usize, ch, None) }

/// A microphone, or the sound going to a set of speakers.
pub struct Capture { client: AudioClient, cap: AudioCaptureClient, event: Option<Handle>, ch: usize, bytes: Vec<u8> }
impl Capture {
    pub fn open(id: &str, raw: bool, loopback: bool) -> Result<Self> {
        let dev = open(id)?;
        let mut client = dev.get_iaudioclient()?;
        if raw && !loopback {
            // Skips effects added by Windows or the driver. Devices without a raw mode refuse; use them as they are.
            if client.set_properties(AudioClientProperties::new().set_option(StreamOption::Raw)).is_err() { client = dev.get_iaudioclient()?; }
        }
        let ch = client.get_mixformat()?.get_nchannels().clamp(1, 8) as usize;
        let mode = if loopback { StreamMode::PollingShared { autoconvert: true, buffer_duration_hns: 2_000_000 } } else { StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 1_000_000 } };
        client.initialize_client(&float(ch), Direction::Capture, mode, None)?;
        let event = if loopback { None } else { Some(client.set_get_eventhandle()?) };
        let size = client.get_buffer_size()? as usize;
        let cap = client.get_audiocaptureclient()?;
        client.start_stream()?;
        Ok(Self { client, cap, event, ch, bytes: vec![0; size.max(4800) * ch * 4] })
    }
    /// False when the device stayed silent for the whole time, which means it is gone or asleep.
    pub fn wait(&self, ms: u32) -> bool { self.event.as_ref().is_none_or(|e| e.wait_for_event(ms).is_ok()) }
    pub fn read(&mut self, pick: Channel, mut sink: impl FnMut(f32)) -> Result<usize> {
        let mut total = 0;
        while let Some(n) = self.cap.get_next_packet_size()? {
            if n == 0 { break; }
            let need = n as usize * self.ch * 4;
            if self.bytes.len() < need { self.bytes.resize(need, 0); }
            let (got, _) = self.cap.read_from_device(&mut self.bytes)?;
            if got == 0 { break; }
            for f in self.bytes[..got as usize * self.ch * 4].chunks_exact(self.ch * 4) {
                let s = |i: usize| f32::from_le_bytes(f[i * 4..i * 4 + 4].try_into().unwrap());
                sink(match pick { Channel::Left => s(0), Channel::Right => s(1.min(self.ch - 1)), Channel::Mix => { let n = self.ch.min(2); (0..n).map(s).sum::<f32>() / n as f32 } });
            }
            total += got as usize;
        }
        Ok(total)
    }
}
impl Drop for Capture { fn drop(&mut self) { let _ = self.client.stop_stream(); } }

/// Plays a stream of samples to one Windows device and keeps going through unplugging and format changes.
pub struct Player { stop: Arc<AtomicBool>, pub gaps: Arc<AtomicU32>, pub ok: Arc<AtomicBool>, join: Option<thread::JoinHandle<Consumer<f32>>> }
impl Player {
    pub fn start(id: String, mut src: Consumer<f32>, reserve: Arc<AtomicU32>) -> Self {
        let (stop, gaps, ok): (Arc<AtomicBool>, Arc<AtomicU32>, Arc<AtomicBool>) = Default::default();
        let (s, g, o) = (stop.clone(), gaps.clone(), ok.clone());
        let join = thread::Builder::new().name("hush-out".into()).spawn(move || {
            crate::audio_thread();
            while !s.load(Relaxed) {
                if let Err(e) = play(&id, &mut src, &reserve, &s, &g, &o) { log::warn!("output: {e}"); }
                o.store(false, Relaxed);
                for _ in 0..5 { if !s.load(Relaxed) { thread::sleep(Duration::from_millis(100)); } }
            }
            src
        }).ok();
        Self { stop, gaps, ok, join }
    }
    pub fn stop(mut self) -> Option<Consumer<f32>> { self.stop.store(true, Relaxed); self.join.take()?.join().ok() }
}
impl Drop for Player { fn drop(&mut self) { self.stop.store(true, Relaxed); } }

fn play(id: &str, src: &mut Consumer<f32>, reserve: &AtomicU32, stop: &AtomicBool, gaps: &AtomicU32, ok: &AtomicBool) -> Result<()> {
    let dev = open(id)?;
    let mut client = dev.get_iaudioclient()?;
    client.initialize_client(&float(2), Direction::Render, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 }, None)?;
    let event = client.set_get_eventhandle()?;
    let render = client.get_audiorenderclient()?;
    let size = client.get_buffer_size()? as usize;
    let (mut mono, mut bytes) = (vec![0f32; size], Vec::with_capacity(size * 8));
    let mut follow = Follower::new(); let before = gaps.load(Relaxed);
    client.start_stream()?;
    ok.store(true, Relaxed);
    while !stop.load(Relaxed) {
        let n = client.get_available_space_in_frames()? as usize;
        if n > 0 {
            follow.read(src, &mut mono[..n], reserve.load(Relaxed) as usize);
            bytes.clear();
            for v in &mono[..n] { let b = v.to_le_bytes(); bytes.extend_from_slice(&b); bytes.extend_from_slice(&b); }
            render.write_to_device(&bytes, None)?;
            gaps.store(before + follow.gaps, Relaxed);
        }
        event.wait_for_event(1000).map_err(|_| anyhow!("device stopped asking for audio"))?;
    }
    let _ = client.stop_stream();
    Ok(())
}

/// Listens to what the speakers are playing, so echo removal knows what to look for.
pub struct Loopback { stop: Arc<AtomicBool> }
impl Loopback {
    pub fn start(id: String, mut to: Producer<f32>) -> Self {
        let stop: Arc<AtomicBool> = Default::default(); let s = stop.clone();
        let _ = thread::Builder::new().name("hush-loopback".into()).spawn(move || {
            crate::audio_thread();
            while !s.load(Relaxed) {
                let r = (|| -> Result<()> {
                    let mut c = Capture::open(&id, false, true)?;
                    while !s.load(Relaxed) { c.read(Channel::Mix, |v| { let _ = to.push(v); })?; thread::sleep(Duration::from_millis(4)); }
                    Ok(())
                })();
                if let Err(e) = r { log::warn!("speaker listen: {e}"); thread::sleep(Duration::from_millis(500)); }
            }
        });
        Self { stop }
    }
}
impl Drop for Loopback { fn drop(&mut self) { self.stop.store(true, Relaxed); } }

/// The microphone level slider from Windows Sound settings.
pub struct HardwareLevel { vol: IAudioEndpointVolume, original: f32 }
impl HardwareLevel {
    pub fn open(id: &str) -> Result<Self> {
        crate::com();
        unsafe {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let vol: IAudioEndpointVolume = e.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)?;
            let original = vol.GetMasterVolumeLevel()?;
            Ok(Self { vol, original })
        }
    }
    /// Lower by a step, at most 18 dB below where the user had it.
    pub fn lower(&self, step: f32) -> Result<f32> {
        unsafe {
            let (mut lo, mut hi, mut inc) = (0.0, 0.0, 0.0);
            self.vol.GetVolumeRange(&mut lo, &mut hi, &mut inc)?;
            let to = (self.vol.GetMasterVolumeLevel()? - step).max(self.original - 18.0).clamp(lo, hi);
            self.vol.SetMasterVolumeLevel(to, std::ptr::null()).context("the driver does not allow level changes")?;
            Ok(to)
        }
    }
}
impl Drop for HardwareLevel { fn drop(&mut self) { unsafe { let _ = self.vol.SetMasterVolumeLevel(self.original, std::ptr::null()); } } }

pub fn reserve_samples(d: &Devices) -> u32 { (d.buffer * 48.0) as u32 }
