//! The running camera: opens the real one only while someone is looking, improves it, and feeds the Hush camera.
use crate::{OWN, OWN_TEST, brain::Reading, face::{Doing, Face}, capture::{self, Cam, Device, Dial, Found, Kind, Mode, Picture}, gpu::{Gpu, Parcel, Picture as Art}, hardware::{self, Known, Sheet}, look::Look, seer::Seer, studio::Studio, tools::{self, Tool, Tools}, usbcam::*};
use anyhow::{Result, anyhow};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, HashMap, VecDeque}, sync::{Arc, Condvar, atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*}, mpsc}, thread, time::{Duration, Instant}};


/// How one physical camera is driven. Kept per model, so it survives another USB port.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Rig {
    /// None lets Hush choose from what the camera offers and what the test measured.
    pub mode: Option<Mode>, /// "picture" for the most detail, "speed" for the most pictures a second.
    pub priority: String,
    /// Stops the camera from slowing down in dim light.
    pub full_speed: bool, /// Turns the camera's own sharpening off; it draws halos around everything.
    pub soft: bool, pub mains: Option<i32>, pub dials: BTreeMap<String, Turned>, pub trials: Vec<Trial>,
}
impl Default for Rig { fn default() -> Self { Self { mode: None, priority: "picture".into(), full_speed: true, soft: true, mains: None, dials: BTreeMap::new(), trials: vec![] } } }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turned { pub value: i32, pub auto: bool }
/// What the test saw when it really used a mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trial { pub mode: Mode, /// New pictures a second, repeats not counted.
    pub fps: f32, /// The same with the camera's own low-light slowdown left on.
    pub slow: Option<f32>, pub error: Option<String> }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Setup { /// Whether the Hush camera is plugged into Windows.
    pub on: bool, /// Id of the chosen camera; empty takes the first one.
    pub camera: String, pub key: String, /// Off passes the camera through untouched.
    pub improve: bool, pub look: Look, pub preset: String, pub rigs: BTreeMap<String, Rig> }
impl Default for Setup { fn default() -> Self { Self { on: false, camera: String::new(), key: String::new(), improve: true, look: Look::default(), preset: "dslr".into(), rigs: BTreeMap::new() } } }
impl Setup { pub fn sanitized(mut self) -> Self { self.look = self.look.sanitized(); self } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase { #[default] Idle, Starting, Live, Testing, Missing, Failed }

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub phase: Phase, pub error: Option<String>, pub warning: Option<String>, pub covered: bool,
    /// Whether another app is showing the Hush camera, and at what size and speed.
    pub used: bool, pub asked: Option<(u32, u32, f32)>, /// What happens to the face in a 4K picture.
    pub face: Doing, pub attached: bool,
    pub mode: Option<Mode>, /// Pictures a second: arriving, and leaving for the other app.
    pub fps: f32, pub sent: f32, /// Milliseconds from the camera to the other app, and spent on each picture.
    pub delay: f32, pub work: f32, pub graphics: String, pub reading: Reading, pub dials: Vec<Dial>, pub may_slow: Option<bool>, pub mains: Option<i32>, pub modes: Vec<Mode>, pub progress: Option<(usize, usize)>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Cameras { pub list: Vec<Found>, pub chosen: Option<Found>, pub sheet: Option<Sheet>, pub known: Option<Known>, pub looked: bool }

/// What the window wants to see: size, and how much of the left side shows the untouched camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watch { pub w: u32, pub h: u32, pub wipe: f32 }
type Sink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

#[derive(Default)]
struct Outbox { due: Mutex<VecDeque<(Instant, Ask, Vec<u8>)>>, /// Used pictures, to be filled again: new memory for 12 MB takes a while.
    spare: Mutex<Vec<Vec<u8>>>, bell: (std::sync::Mutex<u64>, Condvar) }
impl Outbox {
    fn put(&self, covered: &AtomicBool, at: Instant, ask: Ask, v: Vec<u8>) { { let mut q = self.due.lock(); if covered.load(Relaxed) { return; } while q.len() > 3 { q.pop_front(); } q.push_back((at, ask, v)); } *self.bell.0.lock().unwrap() += 1; self.bell.1.notify_all(); }
    /// Covering and handing in take the same lock, so a picture that was still being made cannot slip in after the cover.
    fn cover(&self, flag: &AtomicBool, on: bool) { let mut q = self.due.lock(); flag.store(on, Relaxed); if on { q.clear(); } }
}
struct Shared { trial: bool, tools: Tools, setup: Mutex<(Setup, u64)>, status: Mutex<Status>, cameras: Mutex<Cameras>, watch: Mutex<Option<(Watch, Instant)>>, cover: AtomicBool, test: AtomicBool, stop: AtomicBool, worker: Mutex<Option<thread::JoinHandle<()>>>, out: Outbox, ask: Mutex<Option<Ask>>, usb: Mutex<Option<UsbCam>>, given: AtomicU64, /// Milliseconds from the camera until the last picture was ready to go out, as bits.
    late: AtomicU32, show: (std::sync::Mutex<VecDeque<(Instant, u32, u32, Vec<u8>)>>, Condvar), nudge: (std::sync::Mutex<bool>, Condvar) }

/// Hands finished pictures to Windows at the moment they are due.
struct Mouth(Arc<Shared>, Instant);
impl Feed for Mouth { fn next(&mut self, ask: Ask, _: &[Knob], out: &mut Vec<u8>) -> bool {
    let s = &self.0; *s.ask.lock() = Some(ask); s.nudge(); let end = Instant::now() + Duration::from_millis(300);
    loop {
        let now = Instant::now(); let mut wait = end.saturating_duration_since(now);
        { let mut q = s.out.due.lock(); while q.front().is_some_and(|f| f.1 != ask) { q.pop_front(); }
          if let Some(f) = q.front() { if f.0 <= now { let f = q.pop_front().unwrap(); drop(q); let old = std::mem::replace(out, f.2); let mut k = s.out.spare.lock(); if k.len() < 3 { k.push(old); } drop(k); self.1 = now; s.given.fetch_add(1, Relaxed); return true; } wait = wait.min(f.0 - now); } }
        if now >= end { break; }
        let g = s.out.bell.0.lock().unwrap(); let _ = s.out.bell.1.wait_timeout(g, wait);
    }
    // Nothing to show: a calm card a few times a second, so the other app does not think the camera broke.
    card(ask, out); true
} }

impl tools::Host for Shared {
    fn tools(&self) -> &Tools { &self.tools }
    fn wake(&self) { self.nudge(); }
    fn cover(&self) { self.out.cover(&self.cover, true); self.nudge(); }
    fn why(&self) -> String { if self.cover.load(Relaxed) { return "Your camera is covered in Hush.".into(); } let s = self.status.lock(); s.error.clone().unwrap_or_else(|| match s.phase { Phase::Testing => "Hush is testing the camera.", _ => "The camera is starting." }.into()) }
}
pub struct Live(Arc<Shared>);
impl Shared {
    fn nudge(&self) { *self.nudge.0.lock().unwrap() = true; self.nudge.1.notify_all(); }
    fn rest(&self, t: Duration) { let g = self.nudge.0.lock().unwrap(); let mut g = if *g { g } else { self.nudge.1.wait_timeout(g, t).unwrap().0 }; *g = false; }
    fn used(&self) -> bool { self.usb.lock().as_ref().is_some_and(|u| u.attached.load(Relaxed) && u.streaming.load(Relaxed)) }
    /// The window renews its wish while it is open, so a closed or frozen window can never keep the camera on.
    fn watching(&self) -> Option<Watch> { self.watch.lock().filter(|w| w.1.elapsed() < Duration::from_secs(3)).map(|w| w.0) }
}
impl Live {
    /// `trial` is for a test copy: its camera has another name and address.
    pub fn start(setup: Setup, sink: Sink, trial: bool) -> Self {
        let s = Arc::new(Shared { trial, tools: Default::default(), setup: Mutex::new((setup.sanitized(), 1)), status: Default::default(), cameras: Default::default(), watch: Default::default(), cover: false.into(), test: false.into(), stop: false.into(), worker: Default::default(), out: Default::default(), ask: Default::default(), usb: Default::default(), given: 0.into(), late: 0.into(), show: Default::default(), nudge: Default::default() });
        let a = s.clone(); *s.worker.lock() = thread::Builder::new().name("hush-camera".into()).spawn(move || { crate::hurry(); work(&a) }).ok();
        let a = s.clone(); let _ = thread::Builder::new().name("hush-finder".into()).spawn(move || find(&a));
        let a = s.clone(); let _ = thread::Builder::new().name("hush-preview".into()).spawn(move || loop {
            let g = a.show.0.lock().unwrap(); let mut g = a.show.1.wait_timeout_while(g, Duration::from_millis(500), |v| v.is_empty()).unwrap().0; let next = g.pop_front(); drop(g); if a.stop.load(Relaxed) { return; }
            if let Some((due, w, h, rgba)) = next { let mut j = Vec::with_capacity(200_000); let mut e = jpeg_encoder::Encoder::new(&mut j, 88); e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1); if e.encode(&rgba, w as u16, h as u16, jpeg_encoder::ColorType::Rgba).is_ok() { thread::sleep(due.saturating_duration_since(Instant::now())); sink(j); } }
        });
        Self(s)
    }
    pub fn setup(&self) -> Setup { self.0.setup.lock().0.clone() }
    pub fn set(&self, v: Setup) { let mut s = self.0.setup.lock(); s.0 = v.sanitized(); s.1 += 1; drop(s); self.0.nudge(); }
    pub fn change(&self, f: impl FnOnce(&mut Setup)) { let mut s = self.0.setup.lock(); f(&mut s.0); s.0 = s.0.clone().sanitized(); s.1 += 1; drop(s); self.0.nudge(); }
    pub fn status(&self) -> Status { let mut s = self.0.status.lock().clone(); s.used = self.0.used(); s.covered = self.0.cover.load(Relaxed); s.attached = self.attached(); s.asked = self.0.ask.lock().filter(|_| s.used).map(|a| (a.w, a.h, 1e7 / a.interval as f32)); s }
    pub fn cameras(&self) -> Cameras { self.0.cameras.lock().clone() }
    pub fn watch(&self, w: Option<Watch>) { let new = { let mut g = self.0.watch.lock(); let was = g.is_some_and(|g| g.1.elapsed() < Duration::from_secs(3)); *g = w.map(|w| (Watch { w: w.w.clamp(160, 1920) / 4 * 4, h: w.h.clamp(90, 1080) / 2 * 2, wipe: w.wipe.clamp(0.0, 1.0) }, Instant::now())); !was }; if new { self.0.nudge(); } }
    /// Opens the line for other programs. Nobody gets in until `let_tools` says so.
    pub fn serve_tools(&self, name: String, ask: tools::Ask) { tools::serve(Arc::downgrade(&self.0), name, ask); }
    pub fn let_tools(&self, on: bool) { if self.0.tools.on() != on { if !on && self.0.tools.private() { self.cover(true); } self.0.tools.set(on); self.0.nudge(); } }
    pub fn tools(&self) -> Vec<Tool> { self.0.tools.list() }
    pub fn covered(&self) -> bool { self.0.cover.load(Relaxed) }
    /// Covering closes the real camera, so its light goes out too.
    pub fn cover(&self, on: bool) { self.0.out.cover(&self.0.cover, on); self.0.nudge(); }
    pub fn test(&self, on: bool) { self.0.test.store(on, Relaxed); self.0.nudge(); }
    pub fn plug(&self) -> Result<u16> {
        let mut u = self.0.usb.lock(); if let Some(u) = &*u { return Ok(u.port); }
        let sizes = |fast: &[u32]| [(1920, 1080), (1280, 720), (960, 540), (640, 480), (640, 360)].map(|(w, h)| Size::new(w, h, fast)).to_vec();
        let (name, serial, id, port) = if self.0.trial { ("Hush Camera Test", "HUSHCAMT", OWN_TEST, 47_812) } else { ("Hush Camera", "HUSHCAM1", OWN, 47_811) };
        // 4K comes last: apps that take the first size they see stay at 1080p.
        let mut nv12 = sizes(&[60, 30]); nv12.push(Size::new(3840, 2160, &[30]));
        let m = Model { name: name.into(), maker: "Hush".into(), serial: serial.into(), vendor: id.0, product: id.1, bus_id: self.bus(), lenient: false, knobs: vec![], formats: vec![Format { pixel: Pixel::Nv12, sizes: nv12 }, Format { pixel: Pixel::Yuy2, sizes: sizes(&[30]) }] };
        // A fixed port first, so Windows can keep its connection when Hush restarts.
        let feed = || Mouth(self.0.clone(), Instant::now()); let c = UsbCam::start(m.clone(), feed(), port).or_else(|_| UsbCam::start(m, feed(), 0))?; let p = c.port; *u = Some(c); Ok(p)
    }
    pub fn bus(&self) -> &'static str { if self.0.trial { "1-4" } else { "1-2" } }
    pub fn unplug(&self) { self.0.usb.lock().take(); }
    pub fn port(&self) -> Option<u16> { self.0.usb.lock().as_ref().map(|u| u.port) }
    pub fn attached(&self) -> bool { self.0.usb.lock().as_ref().is_some_and(|u| u.attached.load(Relaxed)) }
}
impl Live {
    /// Lets go of the camera and waits until it has its own settings back. Without the wait the program could end first.
    pub fn close(&self) { self.0.stop.store(true, Relaxed); self.0.nudge(); self.unplug(); if let Some(w) = self.0.worker.lock().take() { let end = Instant::now() + Duration::from_secs(3); while !w.is_finished() && Instant::now() < end { thread::sleep(Duration::from_millis(10)); } } }
}
impl Drop for Live { fn drop(&mut self) { self.close(); } }

/// Automatic stays with the camera it has: plugging in another one must never put that one on a stream by itself.
fn pick<'a>(list: &'a [Found], id: &str, key: &str, last: Option<&str>) -> Option<&'a Found> {
    if id.is_empty() { list.iter().find(|f| Some(f.id.as_str()) == last).or(list.first()) } else { list.iter().find(|f| f.id == id).or_else(|| list.iter().find(|f| f.key() == key)) }
}
/// Keeps the list of cameras fresh, quickly while someone is looking and slowly otherwise.
fn find(s: &Shared) {
    let mut n = 0u32; let mut read: Option<(String, Option<Sheet>)> = None; let mut last: Option<String> = None;
    while !s.stop.load(Relaxed) {
        if n % 5 == 0 && (n == 0 || s.watching().is_some() || s.used() || n % 100 == 0) {
            let list = capture::list().unwrap_or_else(|e| { log::warn!("cameras: {e}"); vec![] }); let (id, key) = { let c = s.setup.lock(); (c.0.camera.clone(), c.0.key.clone()) };
            let chosen = pick(&list, &id, &key, last.as_deref()).cloned(); last = chosen.as_ref().map(|c| c.id.clone());
            if let Some(c) = &chosen && read.as_ref().is_none_or(|r| r.0 != c.id) { read = Some((c.id.clone(), hardware::read(&c.id).map_err(|e| log::info!("camera sheet: {e}")).ok())); }
            let known = chosen.as_ref().and_then(|c| hardware::known(c.vendor?, c.product?)); let sheet = read.as_ref().filter(|r| chosen.as_ref().is_some_and(|c| c.id == r.0)).and_then(|r| r.1.clone());
            if chosen.is_none() { read = None; } let new = Cameras { list, chosen, sheet, known, looked: true }; let mut c = s.cameras.lock(); if *c != new { *c = new; drop(c); s.nudge(); }
        }
        n = n.wrapping_add(1); thread::sleep(Duration::from_millis(300));
    }
}

/// The best mode for the wish, going by measured speed where there is one.
pub fn choose(modes: &[Mode], rig: &Rig) -> Option<Mode> {
    if let Some(m) = rig.mode && let Some(m) = modes.iter().find(|x| x.same(&m)) { return Some(*m); }
    let real = |m: &Mode| rig.trials.iter().find(|t| t.mode.same(m)).map_or(m.fps, |t| if t.error.is_some() { 0.0 } else { t.fps }); let area = |m: &Mode| (m.w * m.h) as f32; let tidy = |m: &Mode| (m.kind != Kind::Mjpg) as u8 as f32;
    let key = |m: &Mode| -> [f32; 4] { let f = real(m); let a = area(m); let fits = a <= 1920.0 * 1200.0;
        if rig.priority == "speed" { [(m.h >= 480 && fits) as u8 as f32, (f / 5.0).round(), a, tidy(m)] }
        // Above 30 a second every picture gets half the light, which costs a small sensor more than it gives.
        else { [(f >= 23.0 && fits) as u8 as f32, a, -((f - 30.0).abs() / 5.0).round(), tidy(m)] } };
    modes.iter().copied().max_by(|a, b| key(a).iter().zip(key(b)).map(|(x, y)| x.total_cmp(&y)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal))
}

/// One open camera with the settings Hush put into it, and how to put them back.
struct Session { id: String, cam: Cam, modes: Vec<Mode>, before: Vec<Dial>, slow: Option<bool>, mains: Option<i32>, since: Instant, rates: VecDeque<Instant>, last_clock: f64 }
impl Session {
    fn open(id: &str, rig: &Rig) -> Result<Self> {
        let d = Device::open(id)?; let modes = d.modes.clone(); let mode = choose(&modes, rig).ok_or_else(|| anyhow!("This camera offers no picture format Hush can read."))?;
        let dials = d.dials(); let (before, slow, mains) = (dials.all(), dials.may_slow(), dials.mains()); let cam = d.play(mode)?; let s = Self { id: id.into(), cam, modes, before, slow, mains, since: Instant::now(), rates: VecDeque::new(), last_clock: 0.0 }; s.apply(rig, None); Ok(s)
    }
    /// Sends only what changed; every setting is a slow little conversation with the camera.
    fn apply(&self, rig: &Rig, old: Option<&Rig>) {
        let d = &self.cam.dials; if self.slow.is_some() && old.is_none_or(|o| o.full_speed != rig.full_speed) { d.set_may_slow(!rig.full_speed); }
        if let Some(m) = self.mains && old.is_none_or(|o| o.mains != rig.mains) { d.set_mains(rig.mains.unwrap_or(m)); }
        for b in &self.before {
            let want = |r: &Rig| r.dials.get(b.id).copied().unwrap_or(if b.id == "sharpness" && r.soft { Turned { value: b.min, auto: false } } else { Turned { value: b.value, auto: b.auto } }); let w = want(rig);
            let was = old.map_or(Turned { value: b.value, auto: b.auto }, want); if w != was { let _ = d.set(b.id, w.value.clamp(b.min, b.max), w.auto && b.can_auto); }
        }
    }
    fn count(&mut self, p: &Picture) -> f32 { if !p.same { self.rates.push_back(p.at); } while self.rates.front().is_some_and(|t| p.at - *t > Duration::from_millis(1500)) { self.rates.pop_front(); } let n = self.rates.len(); if n < 3 { 0.0 } else { (n - 1) as f32 / (self.rates[n - 1] - self.rates[0]).as_secs_f32().max(1e-3) } }
}
impl Drop for Session { fn drop(&mut self) {
    // Other apps get the camera back the way it was.
    let d = &self.cam.dials; if let Some(v) = self.slow { d.set_may_slow(v); } if let Some(v) = self.mains { d.set_mains(v); } let now = d.all(); for b in &self.before { if now.iter().any(|n| n.id == b.id && (n.auto != b.auto || (!b.auto && n.value != b.value))) { let _ = d.set(b.id, b.value, b.auto); } }
} }

struct Bench { gpu: Arc<Gpu>, seer: Option<Seer>, tried: bool, face: Redraw, studio: Option<Studio>, /// Pictures from other programs, by layer, with the version that is on the graphics card.
    art: HashMap<u64, (u64, Art)>, count: u64 }
/// The models for a face in 4K load beside the running picture, and a failure costs only them.
enum Redraw { Not, Loading(thread::JoinHandle<Result<Face>>), Ready(Box<Face>), Failed }
impl Redraw {
    fn get(&mut self, wanted: bool) -> Option<&mut Face> {
        if !wanted { return None; } if matches!(self, Self::Not) { *self = thread::Builder::new().name("hush-face".into()).spawn(Face::load).map_or(Self::Failed, Self::Loading); }
        if matches!(self, Self::Loading(t) if t.is_finished()) && let Self::Loading(t) = std::mem::replace(self, Self::Failed) { match t.join().unwrap_or_else(|_| Err(anyhow!("stopped while loading"))) { Ok(f) => *self = Self::Ready(Box::new(f)), Err(e) => log::warn!("face model: {e}") } }
        if let Self::Ready(f) = self { Some(f) } else { None }
    }
}
impl Bench {
    fn hold(&mut self, id: u64, version: u64, w: u32, h: u32, rgba: &[u8]) { match self.art.get_mut(&id) { Some(a) if a.0 == version => {} Some(a) if self.gpu.refill(&a.1, w, h, rgba) => a.0 = version, _ => { self.art.insert(id, (version, self.gpu.picture(w, h, rgba))); } } }
}

/// Where the picture that a program hands back sits among the layers.
const FILTER: u64 = 0;
/// Waits for finished pictures while the next one is already being made.
enum Load { Card(Ask, Vec<u8>), Picture(Ask, Parcel), Preview(Watch, Parcel) }
fn carry(s: &Shared, jobs: mpsc::Receiver<(Instant, Instant, Load)>) {
    for (seen, due, load) in jobs { let (ask, v) = match load {
        Load::Preview(w, p) => { let mut v = vec![]; if let Err(e) = p.open(&mut v) { log::error!("preview: {e:#}"); continue; } if s.cover.load(Relaxed) { continue; } let mut q = s.show.0.lock().unwrap(); while q.len() > 2 { q.pop_front(); } q.push_back((due, w.w, w.h, v)); s.show.1.notify_all(); continue; }
        Load::Card(a, v) => (a, v), Load::Picture(a, p) => { let mut v = s.out.spare.lock().pop().unwrap_or_default(); if let Err(e) = p.open(&mut v) { log::error!("picture: {e:#}"); continue; } (a, v) } }; s.late.store((seen.elapsed().max(due.saturating_duration_since(seen)).as_secs_f32() * 1000.0).to_bits(), Relaxed); s.out.put(&s.cover, due, ask, v); }
}
fn work(s: &Arc<Shared>) {
    // Never more than one round on the way, so a slow card shows up as fewer pictures and not as growing delay.
    let (send, jobs) = mpsc::sync_channel(4); let a = s.clone(); let _ = thread::Builder::new().name("hush-carry".into()).spawn(move || { crate::hurry(); carry(&a, jobs) });
    let mut bench: Option<Bench> = None; let mut ses: Option<Session> = None; let mut seen = (0u64, Rig::default()); let mut idle = Instant::now(); let mut retry = Instant::now(); let (mut clock, mut shown) = (Instant::now(), Instant::now()); let mut slow = Instant::now(); let mut given = (Instant::now(), 0u64); let mut before = Duration::ZERO;
    let fail = |e: String, missing: bool| { let mut t = s.status.lock(); if t.error.as_ref() != Some(&e) { log::warn!("camera: {e}"); } t.phase = if missing { Phase::Missing } else { Phase::Failed }; t.error = Some(e); t.fps = 0.0; };
    while !s.stop.load(Relaxed) {
        let used = s.used(); let watch = s.watching(); let feeds = s.tools.feeds(); let covered = s.cover.load(Relaxed); let (setup, version) = { let c = s.setup.lock(); (c.0.clone(), c.1) };
        if s.test.load(Relaxed) && !covered { ses = None; test(s); s.test.store(false, Relaxed); continue; }
        if !(used || watch.is_some() || feeds.iter().any(|f| f.alive())) || covered {
            if ses.is_some() && (covered || idle.elapsed() > Duration::from_secs(2)) { ses = None; if let Some(b) = &mut bench { b.studio = None; } }
            if ses.is_none() { let mut t = s.status.lock(); t.phase = Phase::Idle; t.error = None; t.warning = None; t.fps = 0.0; t.sent = 0.0; t.mode = None; t.face = Doing::Off; }
            // Give the graphics memory back when nobody has needed it for a while.
            if idle.elapsed() > Duration::from_secs(45) { bench = None; } s.rest(Duration::from_millis(250)); continue;
        }
        idle = Instant::now();
        let cams = s.cameras.lock().clone(); let Some(found) = cams.chosen else { ses = None; if cams.looked { fail(if cams.list.is_empty() { "No camera is plugged in.".into() } else { "The camera you picked is not plugged in.".into() }, true); } s.rest(Duration::from_millis(250)); continue };
        let rig = setup.rigs.get(&found.key()).cloned().unwrap_or_default();
        if let Some(x) = &ses { if x.id != found.id || choose(&x.modes, &rig).is_some_and(|m| !m.same(&x.cam.mode)) { ses = None; } else if version != seen.0 { x.apply(&rig, Some(&seen.1)); } } seen = (version, rig.clone());
        if bench.is_none() { { s.status.lock().phase = Phase::Starting; } match Gpu::new() { Ok(gpu) => { s.status.lock().graphics = gpu.name.clone(); bench = Some(Bench { gpu, seer: None, tried: false, face: Redraw::Not, studio: None, art: HashMap::new(), count: 0 }) } Err(e) => { fail(e.to_string(), false); s.rest(Duration::from_secs(5)); continue; } } }
        let b = bench.as_mut().unwrap(); let look = if setup.improve { setup.look.clone() } else { Look { strength: 0.0, mirror: setup.look.mirror, framing: setup.look.framing.clone(), ..Look::default() } };
        if look.needs_person() && b.seer.is_none() && !b.tried { b.tried = true; if ses.is_none() { s.status.lock().phase = Phase::Starting; } match Seer::load(true) { Ok(x) => b.seer = Some(x), Err(e) => { log::error!("person model: {e}"); s.status.lock().warning = Some("Hush could not load the part that finds you in the picture, so blur, framing and skin are off.".into()); } } }
        if ses.is_none() {
            if Instant::now() < retry { s.rest(Duration::from_millis(200)); continue; } { let mut t = s.status.lock(); if t.error.is_none() { t.phase = Phase::Starting; } }
            match Session::open(&found.id, &rig) { Ok(x) => { log::info!("camera open: {} {:?}", found.name, x.cam.mode); let mut t = s.status.lock(); t.modes = x.modes.clone(); t.mode = Some(x.cam.mode); drop(t); b.studio = None; ses = Some(x); } Err(e) => { fail(e.to_string(), false); retry = Instant::now() + Duration::from_secs(2); continue; } }
        }
        let x = ses.as_mut().unwrap();
        let pic = match x.cam.next(Duration::from_millis(250)) { Ok(Some(p)) => p, Ok(None) => { if x.since.elapsed() > Duration::from_secs(6) { fail("The camera is on but sends no pictures. Unplug it, wait a moment and plug it back in.".into(), false); ses = None; retry = Instant::now() + Duration::from_secs(2); } continue } Err(e) => { fail(e.to_string(), false); ses = None; retry = Instant::now() + Duration::from_secs(1); continue; } };
        let fps = x.count(&pic); x.since = Instant::now(); let ask = s.ask.lock().filter(|_| used); let out = ask.map_or((1920, 1080), |a| (a.w, a.h));
        // An app that asked for 30 gets 30, even from a faster camera.
        if let Some(a) = ask && watch.is_none() && feeds.is_empty() && pic.clock > x.last_clock && pic.clock - x.last_clock < a.interval as f64 / 1e7 * 0.7 { x.cam.recycle(pic); continue; }
        // From the measured rate: the time between two single pictures jumps around too much to plan with.
        let rate = if fps > 4.0 { 1000.0 / fps } else { 33.0 }; let budget = match ask { Some(a) if watch.is_none() && feeds.is_empty() => rate.max(a.interval as f32 / 1e4), _ => rate };
        let step = (pic.clock - x.last_clock).clamp(0.004, 0.2) as f32; x.last_clock = pic.clock;
        if b.studio.as_ref().is_none_or(|t| (t.path.input, t.path.src, t.path.out) != (pic.input, (x.cam.mode.w, x.cam.mode.h), out)) { let old = b.studio.take().map(|t| t.brain); let mut t = Studio::new(b.gpu.clone(), pic.input, (x.cam.mode.w, x.cam.mode.h), out); if let Some(o) = old { t.brain = o; } b.studio = Some(t); }
        let r = (|| -> Result<()> {
            let t = b.studio.as_mut().unwrap(); t.path.colors = pic.colors; t.budget = budget; let wanted = Studio::wants_face(&look, t.path.src, out); t.picture(&pic.bytes, &look, b.seer.as_mut(), b.face.get(wanted), step)?; if wanted { match b.face { Redraw::Loading(_) => t.face = Doing::Loading, Redraw::Failed => t.face = Doing::Failed, _ => if t.face == Doing::Failed { b.face = Redraw::Failed; } } } let made = Instant::now(); b.count += 1; let n = b.count;
            for f in &feeds { f.put(n, |v| t.path.pixels(f.w, f.h, f.bgr, f.raw, v))?; }
            // A program that changes the picture gets most of the time until the next one. A slower one shows its newest finished picture instead.
            let filter = feeds.iter().find(|f| f.filter); let asked = Instant::now(); let done = filter.and_then(|f| f.result(n, pic.at + Duration::from_secs_f32(step * 0.75))); let waited = asked.elapsed(); let hide = done.is_none() && filter.is_some_and(|f| f.private);
            let layers: Vec<_> = s.tools.layers().into_iter().map(|l| { let a = l.art(); (l, a) }).collect(); b.art.retain(|k, _| *k == FILTER || layers.iter().any(|l| l.0.id == *k));
            if let (Some(f), Some((v, n))) = (filter, &done) { b.hold(FILTER, *n, f.w, f.h, v); } for (l, a) in &layers { b.hold(l.id, a.version, l.w, l.h, &a.pixels); }
            let on_top: Vec<_> = done.iter().map(|_| (&b.art[&FILTER].1, [0.0, 0.0, 1.0, 1.0], 1.0)).chain(layers.iter().map(|(l, a)| (&b.art[&l.id].1, a.place, a.opacity))).collect(); let t = b.studio.as_mut().unwrap();
            if s.cover.load(Relaxed) { return Ok(()); }
            // The window shows the in-between pictures too, unless the other app asked for 30 and gets only that.
            let half = Duration::from_secs_f32(step / 2.0); // Hush's own window can be on a stream as well, so what a private program hides stays hidden there, also in Compare.
            let peek = watch.filter(|_| !hide && shown.elapsed() > Duration::from_millis(14)).map(|w| Watch { wipe: if filter.is_some_and(|f| f.private) { 0.0 } else { w.wipe }, ..w }); if peek.is_some() { shown = Instant::now(); }
            let double = look.smooth.on && step > 0.024 && t.ready() && filter.is_none() && ask.map_or(peek.is_some(), |a| a.interval < 200_000);
            let show = |due: Instant, w: Watch, p: Parcel| { let _ = send.send((pic.at, due, Load::Preview(w, p))); };
            // Every second picture takes less work. All of them leave equally long after the camera sent them, or the movement would stutter.
            let took = pic.at.elapsed(); let now = pic.at + took.max(before.min(Duration::from_secs_f32(step))); before = took;
            if let Some(a) = ask {
                if double { t.path.between(); t.path.paint(true, &on_top); let _ = send.send((pic.at, now, Load::Picture(a, t.path.ship(true, a.pixel, a.w, a.h)))); if let Some(w) = peek { show(now, w, t.path.preview(true, w.w, w.h, w.wipe)); } }
                t.path.paint(false, &on_top); let load = if hide { let mut v = vec![]; card(a, &mut v); Load::Card(a, v) } else { Load::Picture(a, t.path.ship(false, a.pixel, a.w, a.h)) }; let _ = send.send((pic.at, if double { now + half } else { now }, load));
            }
            if let Some(w) = peek {
                if ask.is_none() { if double { t.path.between(); t.path.paint(true, &on_top); show(now, w, t.path.preview(true, w.w, w.h, w.wipe)); } t.path.paint(false, &on_top); }
                show(if double { now + half } else { now }, w, t.path.preview(false, w.w, w.h, w.wipe));
            }
            t.after = (made.elapsed() - waited).as_secs_f32() * 1000.0; Ok(())
        })();
        if let Err(e) = r { log::error!("picture: {e:#}"); fail("The graphics card stopped answering. Hush is starting it again.".into(), false); bench = None; ses = None; retry = Instant::now() + Duration::from_secs(1); continue; }
        let work = if ask.is_some() { f32::from_bits(s.late.load(Relaxed)) } else { pic.at.elapsed().as_secs_f32() * 1000.0 }; let mode = x.cam.mode;
        if clock.elapsed() > Duration::from_millis(200) { clock = Instant::now(); let mut g = s.status.lock(); let k = if g.phase == Phase::Live { 0.2 } else { 1.0 }; let total = b.studio.as_ref().map_or(0.0, |t| t.times.total); g.delay += (work - g.delay) * k; g.work += (total - g.work) * k; g.phase = Phase::Live; g.error = None; g.fps = fps; g.mode = Some(mode); if let Some(t) = &b.studio { g.reading = t.brain.read; g.face = t.face; }
            let n = s.given.load(Relaxed); if given.0.elapsed() > Duration::from_millis(900) { g.sent = (n - given.1) as f32 / given.0.elapsed().as_secs_f32(); given = (Instant::now(), n); } }
        if (watch.is_some() || !feeds.is_empty()) && slow.elapsed() > Duration::from_secs(1) { slow = Instant::now(); let d = &x.cam.dials; let (all, may, mains) = (d.all(), d.may_slow(), d.mains()); let mut g = s.status.lock(); g.dials = all; g.may_slow = may; g.mains = mains; }
        x.cam.recycle(pic);
    }
}

/// Uses every worthwhile mode for a moment and writes down what the camera really delivers.
fn test(s: &Shared) {
    let Some(found) = s.cameras.lock().chosen.clone() else { return }; { let mut t = s.status.lock(); t.phase = Phase::Testing; t.error = None; t.progress = Some((0, 1)); }
    let modes = match Device::open(&found.id) { Ok(d) => d.modes.clone(), Err(e) => { let mut t = s.status.lock(); t.phase = Phase::Failed; t.error = Some(e.to_string()); t.progress = None; return; } };
    // The fastest speed of each size and format, largest first.
    let mut list: Vec<Mode> = vec![]; for m in &modes { if m.h < 480 || m.w * m.h > 3840 * 2160 { continue; } match list.iter_mut().find(|x| (x.kind, x.w, x.h) == (m.kind, m.w, m.h)) { Some(x) => if m.fps > x.fps { *x = *m }, None => list.push(*m) } }
    list.sort_by_key(|m| std::cmp::Reverse(((m.w * m.h) as f32 * m.fps.min(60.0)) as u64)); list.truncate(9); let mut trials = vec![];
    for (i, m) in list.iter().enumerate() {
        if !s.test.load(Relaxed) || s.stop.load(Relaxed) || s.cover.load(Relaxed) { break; } s.status.lock().progress = Some((i, list.len())); trials.push(measure(&found.id, *m).unwrap_or_else(|e| Trial { mode: *m, fps: 0.0, slow: None, error: Some(e.to_string()) }));
    }
    let done = trials.len() == list.len() && !list.is_empty(); s.status.lock().progress = None; if done { let mut c = s.setup.lock(); let r = c.0.rigs.entry(found.key()).or_default(); r.trials = trials; r.mode = None; c.1 += 1; }
}
fn measure(id: &str, m: Mode) -> Result<Trial> {
    let c = Device::open(id)?.play(m)?; let was = c.dials.may_slow();
    let run = |slow: bool, t: f32| -> Result<f32> { if was.is_some() { c.dials.set_may_slow(slow); } let (mut n, mut first, mut last) = (0, None, 0.0); let start = Instant::now(); let mut settle = 0.45;
        while start.elapsed().as_secs_f32() < settle + t { match c.next(Duration::from_millis(1500))? { Some(p) => { if start.elapsed().as_secs_f32() < settle { c.recycle(p); continue; } if !p.same { if first.is_none() { first = Some(p.clock); } else { n += 1; } last = p.clock; } c.recycle(p); } None => { if settle > 2.0 { return Err(anyhow!("No pictures arrived.")); } settle += 1.5; } } }
        Ok(first.map_or(0.0, |f| if last > f { n as f32 / (last - f) as f32 } else { 0.0 })) };
    let slow = if was.is_some() { Some(run(true, 0.7)?) } else { None }; let fps = run(false, 0.9); if let Some(w) = was { c.dials.set_may_slow(w); } Ok(Trial { mode: m, fps: fps?, slow, error: None })
}

/// A dark card with a crossed-out camera, drawn straight into the format the other app asked for.
fn card(a: Ask, out: &mut Vec<u8>) {
    let (w, h) = (a.w as usize, a.h as usize); const N: usize = 128; static MARK: &[u8; N * N] = include_bytes!("../data/covered.gray"); let size = h / 6; let (x0, y0) = ((w - size) / 2, (h - size) / 2);
    let y = |x: usize, y: usize| { let m = if x >= x0 && x < x0 + size && y >= y0 && y < y0 + size { MARK[(y - y0) * N / size * N + (x - x0) * N / size] as u32 } else { 0 }; (34 + m * 96 / 255) as u8 };
    out.clear(); if a.pixel == Pixel::Yuy2 { out.reserve(w * h * 2); for j in 0..h { for i in (0..w).step_by(2) { out.extend([y(i, j), 126, y(i + 1, j), 126]); } } } else { out.reserve(w * h * 3 / 2); for j in 0..h { for i in 0..w { out.push(y(i, j)); } } out.resize(w * h * 3 / 2, 126); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(kind: Kind, w: u32, h: u32, fps: f32) -> Mode { Mode { kind, w, h, fps } }
    #[test]
    fn picks_the_mode_that_really_works() {
        let c920 = [m(Kind::Yuy2, 640, 480, 30.0), m(Kind::Yuy2, 1920, 1080, 5.0), m(Kind::Mjpg, 1920, 1080, 30.0), m(Kind::Mjpg, 1280, 720, 30.0)]; let mut r = Rig::default();
        assert_eq!(choose(&c920, &r), Some(c920[2]));
        // The test found that 1080p does not hold its speed, so 720p wins.
        r.trials = vec![Trial { mode: c920[2], fps: 11.0, slow: None, error: None }]; assert_eq!(choose(&c920, &r), Some(c920[3]));
        let fast = [m(Kind::Mjpg, 1920, 1080, 30.0), m(Kind::Mjpg, 1920, 1080, 60.0), m(Kind::Mjpg, 1280, 720, 60.0), m(Kind::Mjpg, 3840, 2160, 30.0), m(Kind::Mjpg, 320, 240, 120.0)]; let mut r = Rig::default();
        assert_eq!(choose(&fast, &r), Some(fast[0])); r.priority = "speed".into(); assert_eq!(choose(&fast, &r), Some(fast[1])); r.mode = Some(fast[3]); assert_eq!(choose(&fast, &r), Some(fast[3]));
        // A choice the camera no longer has falls back instead of failing.
        r.mode = Some(m(Kind::Nv12, 99, 99, 9.0)); assert_eq!(choose(&fast, &r), Some(fast[1])); assert_eq!(choose(&[], &r), None);
    }
    #[test]
    fn automatic_does_not_jump_to_a_new_camera() {
        let f = |id: &str| Found { id: id.into(), name: id.into(), vendor: None, product: None }; let one = [f("b")]; let two = [f("a"), f("b")]; let id = |x: Option<&Found>| x.map(|f| f.id.clone());
        assert_eq!(id(pick(&one, "", "", None)), Some("b".into())); assert_eq!(id(pick(&two, "", "", Some("b"))), Some("b".into())); assert_eq!(id(pick(&two[..1], "", "", Some("b"))), Some("a".into()));
        // A camera picked by hand is never swapped for another one.
        assert_eq!(id(pick(&two, "gone", "gone", Some("b"))), None); assert_eq!(id(pick(&two, "a", "", Some("b"))), Some("a".into()));
    }
    #[test]
    fn nothing_goes_out_after_the_cover() {
        let (o, c, a) = (Outbox::default(), AtomicBool::new(false), Ask { pixel: Pixel::Nv12, w: 640, h: 360, interval: 333_333 }); let left = || o.due.lock().len();
        o.put(&c, Instant::now(), a, vec![1]); assert_eq!(left(), 1); o.cover(&c, true); assert_eq!(left(), 0);
        // This one was still on the graphics card when the cover came.
        o.put(&c, Instant::now(), a, vec![2]); assert_eq!(left(), 0); o.cover(&c, false); o.put(&c, Instant::now(), a, vec![3]); assert_eq!(left(), 1);
    }
    #[test]
    fn card_fills_every_size() { for (p, w, h) in [(Pixel::Nv12, 1920, 1080), (Pixel::Yuy2, 640, 360), (Pixel::Nv12, 640, 480)] { let a = Ask { pixel: p, w, h, interval: 333_333 }; let mut v = vec![]; card(a, &mut v); assert_eq!(v.len(), a.bytes()); assert!(v.iter().any(|y| *y > 120 && *y != 126)); } }
    #[test]
    fn old_and_broken_settings_load() { let s: Setup = serde_json::from_str(r#"{"look":{"blur":{"amount":7},"color":{"look":"nope"},"framing":{"zoom":-3}},"rigs":{"a":{"priority":"speed"}}}"#).unwrap(); let s = s.sanitized(); assert_eq!(s.look.blur.amount, 1.0); assert_eq!(s.look.color.look, "clean"); assert_eq!(s.look.framing.zoom, 1.0); assert!(s.rigs["a"].full_speed); }
}
