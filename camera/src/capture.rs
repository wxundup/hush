//! Real cameras: which ones are plugged in, what they offer, their pictures and their hardware controls.
//! Pictures arrive exactly as the camera made them. Nothing in Windows converts or smooths them first.
use crate::{gpu::Input, jpeg};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, sync::{Arc, Condvar, atomic::{AtomicBool, Ordering::Relaxed}}, thread::JoinHandle, time::{Duration, Instant}};
use windows::{Win32::{Media::{DirectShow::{IAMCameraControl, IAMVideoProcAmp}, KernelStreaming::*, MediaFoundation::*}, System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree}}, core::{GUID, HSTRING, Interface, PWSTR}};

/// Media Foundation objects may be used from any thread; the bindings just do not say so.
struct Any<T>(pub T);
unsafe impl<T> Send for Any<T> {} unsafe impl<T> Sync for Any<T> {}

fn start() -> Result<()> { static ONCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } if *ONCE.get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE).is_ok() }) { Ok(()) } else { bail!("Windows' camera parts are missing. On Windows N, install the Media Feature Pack.") } }

/// What went wrong, in words a person can act on.
fn plain(e: windows::core::Error) -> anyhow::Error {
    log::warn!("camera error {:08X}: {}", e.code().0, e.message());
    anyhow!("{}", match e.code().0 as u32 {
        0x8007_0005 => "Windows is blocking the camera. Allow desktop apps to use it in Settings, Privacy and security, Camera.".into(),
        0xC00D_3EA2 | 0x8007_001F | 0x8007_048F | 0xC00D_3E85 => "The camera was unplugged.".into(),
        0xC00D_3704 | 0x8007_00AA | 0xC00D_3EA3 | 0x8007_0020 => "Another app is using this camera. Close it there, then choose Hush Camera in that app instead.".into(),
        0x8007_05AA | 0x8007_000E => "The USB port has no room left for this camera. Move it to another port.".to_string(),
        c => format!("The camera did not start ({c:08X}).") })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found { pub id: String, pub name: String, pub vendor: Option<u16>, pub product: Option<u16> }
impl Found { /// The same camera on another port keeps its settings.
    pub fn key(&self) -> String { match (self.vendor, self.product) { (Some(v), Some(p)) => format!("{v:04x}:{p:04x} {}", self.name), _ => self.name.clone() } } }

fn hex(id: &str, tag: &str) -> Option<u16> { let l = id.to_ascii_lowercase(); let at = l.find(tag)? + tag.len(); u16::from_str_radix(l.get(at..at + 4)?, 16).ok() }
fn text(a: &IMFActivate, k: &GUID) -> String { let mut s = PWSTR::null(); let mut n = 0; unsafe { if a.GetAllocatedString(k, &mut s, &mut n).is_err() { return String::new(); } let r = s.to_string().unwrap_or_default(); CoTaskMemFree(Some(s.0 as _)); r } }

/// Every camera except the one Hush itself makes.
pub fn list() -> Result<Vec<Found>> {
    start()?; unsafe {
        let mut a = None; MFCreateAttributes(&mut a, 1)?; let a = a.context("no attributes")?; a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let (mut p, mut n) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0u32); MFEnumDeviceSources(&a, &mut p, &mut n)?;
        let all: Vec<_> = (0..n as usize).filter_map(|i| std::ptr::read(p.add(i))).collect(); CoTaskMemFree(Some(p as _));
        Ok(all.iter().map(|x| { let id = text(x, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK); Found { vendor: hex(&id, "vid_"), product: hex(&id, "pid_"), name: text(x, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME), id } })
            .filter(|f| !f.id.is_empty() && ![crate::OWN, crate::OWN_TEST].iter().any(|o| (f.vendor, f.product) == (Some(o.0), Some(o.1)))).collect())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Mjpg, Nv12, Yuy2, I420 }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mode { pub kind: Kind, pub w: u32, pub h: u32, pub fps: f32 }
impl Mode { pub fn same(&self, o: &Mode) -> bool { self.kind == o.kind && self.w == o.w && self.h == o.h && (self.fps - o.fps).abs() < 0.6 }
    /// Megabytes a second on the cable, for the formats that are not compressed.
    pub fn raw_rate(&self) -> Option<f32> { let k = match self.kind { Kind::Mjpg => return None, Kind::Yuy2 => 2.0, _ => 1.5 }; Some(self.w as f32 * self.h as f32 * self.fps * k / 1e6) } }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Colors { pub hd: bool, pub full: bool }

pub struct Picture { pub bytes: Vec<u8>, pub input: Input, pub colors: Colors, pub n: u64, pub at: Instant, /// The camera's own clock, in seconds.
    pub clock: f64, pub wire: usize, pub same: bool }
#[derive(Default)]
struct Slot { new: VecDeque<Picture>, spare: Vec<Vec<u8>>, dead: Option<String>, bad: u32 }
type Shared = Arc<(std::sync::Mutex<Slot>, Condvar)>;

pub struct Device { source: Arc<Any<IMFMediaSource>>, reader: Arc<Any<IMFSourceReader>>, pub modes: Vec<Mode> }
pub struct Cam { pub mode: Mode, pub dials: Dials, slot: Shared, stop: Arc<AtomicBool>, source: Arc<Any<IMFMediaSource>>, thread: Option<JoinHandle<()>> }

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
fn pair(t: &IMFMediaType, k: &GUID) -> (u32, u32) { let v = unsafe { t.GetUINT64(k) }.unwrap_or(0); ((v >> 32) as u32, v as u32) }
fn mode_of(t: &IMFMediaType) -> Option<Mode> { let sub = unsafe { t.GetGUID(&MF_MT_SUBTYPE) }.ok()?; let kind = if sub == MFVideoFormat_MJPG { Kind::Mjpg } else if sub == MFVideoFormat_NV12 { Kind::Nv12 } else if sub == MFVideoFormat_YUY2 { Kind::Yuy2 } else if sub == MFVideoFormat_I420 { Kind::I420 } else { return None };
    let (w, h) = pair(t, &MF_MT_FRAME_SIZE); let (a, b) = pair(t, &MF_MT_FRAME_RATE); if w < 160 || h < 120 || w % 2 != 0 || a == 0 || b == 0 { return None; } Some(Mode { kind, w, h, fps: a as f32 / b as f32 }) }

/// Windows unpacks JPEG itself and lists the result as extra NV12 sizes. Where the JPEG is offered too, Hush unpacks it, better and faster.
/// Many webcams, the Logitech C920 among them, only show up with the unpacked copies: those are then the only way to full size at full speed.
fn tidy(modes: &mut Vec<Mode>, native: Option<&[(u32, u32)]>) { let all = modes.clone(); modes.retain(|m| m.kind != Kind::Nv12 || native.is_some_and(|n| n.contains(&(m.w, m.h))) || !all.iter().any(|x| x.kind == Kind::Mjpg && (x.w, x.h) == (m.w, m.h))); }
impl Device {
    pub fn open(id: &str) -> Result<Self> {
        start()?; unsafe {
            let mut a = None; MFCreateAttributes(&mut a, 2)?; let a = a.context("no attributes")?; a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?; a.SetString(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, &HSTRING::from(id))?;
            let source = MFCreateDeviceSource(&a).map_err(plain)?;
            let mut o = None; MFCreateAttributes(&mut o, 2)?; let o = o.context("no attributes")?; o.SetUINT32(&MF_READWRITE_DISABLE_CONVERTERS, 1)?; o.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &o).map_err(plain)?; let mut modes: Vec<Mode> = vec![];
            for i in 0.. { let Ok(t) = reader.GetNativeMediaType(VIDEO, i) else { break }; if let Some(m) = mode_of(&t) && !modes.iter().any(|x| x.same(&m)) { modes.push(m); } }
            let native = crate::hardware::read(id).ok().map(|s| s.sizes.iter().filter(|l| l.kind == "NV12").map(|l| (l.w, l.h)).collect::<Vec<_>>()); tidy(&mut modes, native.as_deref());
            Ok(Self { source: Arc::new(Any(source)), reader: Arc::new(Any(reader)), modes })
        }
    }
    pub fn dials(&self) -> Dials { Dials::new(&self.source) }
    /// Starts the pictures at the listed speed closest to the one asked for. Speeds that are not listed
    /// cannot work: Windows' USB camera driver swaps them for a listed one before the camera hears of it.
    pub fn play(self, want: Mode) -> Result<Cam> {
        let r = &self.reader.0; unsafe {
            let mut best: Option<(f32, IMFMediaType, Mode)> = None;
            for i in 0.. { let Ok(t) = r.GetNativeMediaType(VIDEO, i) else { break }; let Some(m) = mode_of(&t) else { continue }; if (m.kind, m.w, m.h) != (want.kind, want.w, want.h) { continue; } let off = (m.fps - want.fps).abs(); if best.as_ref().is_none_or(|b| off < b.0) { best = Some((off, t, m)); } }
            let (_, t, mode) = best.context("the camera does not have this picture size")?;
            r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?; r.SetStreamSelection(VIDEO, true)?; r.SetCurrentMediaType(VIDEO, None, &t).map_err(plain)?;
            // Cameras that do not say use the standard-definition colors of the USB video standard.
            let colors = Colors { hd: t.GetUINT32(&MF_MT_YUV_MATRIX).is_ok_and(|m| m == MFVideoTransferMatrix_BT709.0 as u32) && mode.kind != Kind::Mjpg, full: mode.kind == Kind::Mjpg || t.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).is_ok_and(|r| r == MFNominalRange_0_255.0 as u32) };
            let slot: Shared = Default::default(); let stop = Arc::new(AtomicBool::new(false)); let dials = self.dials(); let (reader, s, st, source) = (self.reader.clone(), slot.clone(), stop.clone(), self.source.clone());
            let thread = std::thread::Builder::new().name("hush-lens".into()).spawn(move || { crate::hurry(); let _ = CoInitializeEx(None, COINIT_MULTITHREADED); if let Err(e) = pull(&reader.0, mode, colors, &s, &st) { let mut q = s.0.lock().unwrap(); if !st.load(Relaxed) { q.dead = Some(e.to_string()); } s.1.notify_all(); } })?;
            Ok(Cam { mode, dials, slot, stop, source, thread: Some(thread) })
        }
    }
}
impl Drop for Device { fn drop(&mut self) { if Arc::strong_count(&self.source) == 1 { unsafe { let _ = self.source.0.Shutdown(); } } } }

/// Unpacks pictures and keeps only the newest.
struct Taker { mode: Mode, colors: Colors, slot: Shared, n: u64, last: u64 }
impl Taker {
    fn new(mode: Mode, colors: Colors, slot: Shared) -> Self { Self { mode, colors, slot, n: 0, last: 0 } }
    fn take(&mut self, data: &[u8], clock: f64) -> Result<()> {
        let at = Instant::now(); let mut out = self.slot.0.lock().unwrap().spare.pop().unwrap_or_default();
        // Some cameras pad to a promised speed by sending the same picture twice.
        let print = data.len() as u64 ^ data.iter().skip(64).step_by((data.len() / 509).max(1)).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3)); let same = print == self.last; self.last = print;
        let r = unpack(data, self.mode, &mut out); let mut q = self.slot.0.lock().unwrap();
        match r { Ok(input) => { self.n += 1; while q.new.len() > 1 { let old = q.new.pop_front().unwrap(); q.spare.push(old.bytes); } q.new.push_back(Picture { bytes: out, input, colors: self.colors, n: self.n, at, clock, wire: data.len(), same }); self.slot.1.notify_all(); }
            // A damaged picture is skipped. Only a camera that sends nothing else is worth a message.
            Err(e) => { q.bad += 1; q.spare.push(out); if q.bad > 60 && self.n == 0 { return Err(e); } } }
        Ok(())
    }
}
fn pull(r: &IMFSourceReader, mode: Mode, colors: Colors, slot: &Shared, stop: &AtomicBool) -> Result<()> {
    let mut t = Taker::new(mode, colors, slot.clone());
    while !stop.load(Relaxed) {
        let (mut flags, mut clock, mut sample) = (0u32, 0i64, None); unsafe { r.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut clock), Some(&mut sample)).map_err(plain)?; }
        if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 { bail!("The camera was unplugged."); } let Some(sample) = sample else { continue };
        unsafe { let b = sample.ConvertToContiguousBuffer().map_err(plain)?; let (mut p, mut len) = (std::ptr::null_mut(), 0u32); b.Lock(&mut p, None, Some(&mut len)).map_err(plain)?; let r = t.take(std::slice::from_raw_parts(p, len as usize), clock as f64 / 1e7); let _ = b.Unlock(); r?; }
    }
    Ok(())
}
fn unpack(d: &[u8], m: Mode, out: &mut Vec<u8>) -> Result<Input> {
    let n = (m.w * m.h) as usize; let plain = |need: usize, i: Input, out: &mut Vec<u8>| { if d.len() < need { bail!("The camera sends incomplete pictures. Try another USB port or a shorter cable."); } out.clear(); out.extend_from_slice(&d[..need]); Ok(i) };
    match m.kind { Kind::Nv12 => plain(n * 3 / 2, Input::Nv12, out), Kind::Yuy2 => plain(n * 2, Input::Yuy2, out), Kind::I420 => plain(n * 3 / 2, Input::Planes(m.w / 2, m.h / 2), out), Kind::Mjpg => jpeg::decode(d, m.w, m.h, out).map(|(a, b)| Input::Planes(a, b)) }
}

impl Cam {
    /// The newest picture, waiting up to `wait` for it. Older ones that nobody had time for are dropped.
    pub fn next(&self, wait: Duration) -> Result<Option<Picture>> {
        let mut q = self.slot.0.lock().unwrap(); let end = Instant::now() + wait;
        loop { while q.new.len() > 1 { let old = q.new.pop_front().unwrap(); q.spare.push(old.bytes); } if let Some(p) = q.new.pop_front() { return Ok(Some(p)); } if let Some(e) = &q.dead { bail!("{e}"); } let left = end.saturating_duration_since(Instant::now()); if left.is_zero() { return Ok(None); } q = self.slot.1.wait_timeout(q, left).unwrap().0; }
    }
    pub fn recycle(&self, p: Picture) { let mut q = self.slot.0.lock().unwrap(); if q.spare.len() < 4 { q.spare.push(p.bytes); } }
    pub fn damaged(&self) -> u32 { self.slot.0.lock().unwrap().bad }
}
impl Drop for Cam { fn drop(&mut self) {
    // The reader has to let go first: a source closed underneath it never answers again. A camera that hangs is left behind.
    self.stop.store(true, Relaxed); let t = self.thread.take(); let end = Instant::now() + Duration::from_millis(1200); while t.as_ref().is_some_and(|t| !t.is_finished()) && Instant::now() < end { std::thread::sleep(Duration::from_millis(4)); }
    if let Some(t) = t && t.is_finished() { let _ = t.join(); } unsafe { let _ = self.source.0.Shutdown(); } } }

// ---- the knobs inside the camera ----
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dial { pub id: &'static str, pub min: i32, pub max: i32, pub step: i32, pub def: i32, pub value: i32, pub auto: bool, pub can_auto: bool, pub can_manual: bool }
/// id, whether it belongs to the lens and sensor, and its number in Windows.
const DIALS: &[(&str, bool, i32)] = &[("exposure", true, 4), ("gain", false, 9), ("focus", true, 6), ("zoom", true, 3), ("pan", true, 0), ("tilt", true, 1), ("roll", true, 2), ("iris", true, 5), ("white", false, 7), ("brightness", false, 0), ("contrast", false, 1), ("saturation", false, 3), ("sharpness", false, 4), ("gamma", false, 5), ("hue", false, 2), ("backlight", false, 8)];

#[derive(Clone)]
pub struct Dials(Arc<Any<(Option<IAMCameraControl>, Option<IAMVideoProcAmp>, Option<IKsControl>)>>);
impl Dials {
    fn new(s: &Any<IMFMediaSource>) -> Self { Self(Arc::new(Any((s.0.cast().ok(), s.0.cast().ok(), s.0.cast().ok())))) }
    pub fn all(&self) -> Vec<Dial> { DIALS.iter().filter_map(|d| self.get(d.0)).collect() }
    pub fn get(&self, id: &str) -> Option<Dial> {
        let &(id, lens, n) = DIALS.iter().find(|d| d.0 == id)?; let (mut min, mut max, mut step, mut def, mut caps, mut value, mut flags) = (0, 0, 0, 0, 0, 0, 0);
        unsafe { if lens { let c = self.0.0.0.as_ref()?; c.GetRange(n, &mut min, &mut max, &mut step, &mut def, &mut caps).ok()?; c.Get(n, &mut value, &mut flags).ok()?; } else { let c = self.0.0.1.as_ref()?; c.GetRange(n, &mut min, &mut max, &mut step, &mut def, &mut caps).ok()?; c.Get(n, &mut value, &mut flags).ok()?; } }
        (max > min).then_some(Dial { id, min, max, step: step.max(1), def, value, auto: flags & 1 != 0, can_auto: caps & 1 != 0, can_manual: caps & 2 != 0 })
    }
    pub fn set(&self, id: &str, value: i32, auto: bool) -> Result<()> {
        let &(_, lens, n) = DIALS.iter().find(|d| d.0 == id).context("unknown control")?; let f = if auto { 1 } else { 2 };
        unsafe { if lens { self.0.0.0.as_ref().context("this camera has no such control")?.Set(n, value, f) } else { self.0.0.1.as_ref().context("this camera has no such control")?.Set(n, value, f) } }.map_err(|_| anyhow!("The camera did not accept that value."))
    }
    fn ks(&self, set: GUID, id: u32, value: Option<i32>) -> Option<i32> {
        let c = self.0.0.2.as_ref()?; let mut s = KSPROPERTY_CAMERACONTROL_S { Property: KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: set, Id: id, Flags: if value.is_some() { 2 } else { 1 } } } }, Value: value.unwrap_or(0), Flags: 2, Capabilities: 0 };
        let mut got = 0; let size = size_of_val(&s) as u32; let p = &raw mut s; unsafe { c.KsProperty(p as *const KSIDENTIFIER, size, p as _, size, &mut got).ok()?; } Some(s.Value)
    }
    /// Whether the camera may slow down to gather more light. Most do by default, which is why "30 fps" webcams give 15 in the evening.
    pub fn may_slow(&self) -> Option<bool> { self.ks(PROPSETID_VIDCAP_CAMERACONTROL, 19, None).map(|v| v != 0) }
    pub fn set_may_slow(&self, on: bool) -> bool { self.ks(PROPSETID_VIDCAP_CAMERACONTROL, 19, Some(on as i32)).is_some() }
    /// Flicker of lamps: 0 off, 1 for 50 Hz countries, 2 for 60 Hz countries, 3 automatic.
    pub fn mains(&self) -> Option<i32> { self.ks(PROPSETID_VIDCAP_VIDEOPROCAMP, 13, None) }
    pub fn set_mains(&self, v: i32) -> bool { self.ks(PROPSETID_VIDCAP_VIDEOPROCAMP, 13, Some(v)).is_some() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_the_only_way_to_full_speed() {
        let m = |kind, w, h, fps| Mode { kind, w, h, fps }; let slow = m(Kind::Yuy2, 1920, 1080, 5.0); let copy = m(Kind::Nv12, 1920, 1080, 30.0); let jpeg = m(Kind::Mjpg, 1920, 1080, 30.0);
        let mut c920 = vec![slow, copy]; tidy(&mut c920, Some(&[])); assert_eq!(c920, [slow, copy]);
        let mut other = vec![jpeg, copy]; tidy(&mut other, Some(&[])); assert_eq!(other, [jpeg]); let mut real = vec![jpeg, copy]; tidy(&mut real, Some(&[(1920, 1080)])); assert_eq!(real.len(), 2);
    }
}
