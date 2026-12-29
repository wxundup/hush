//! Runs the live path: mic in, clean voice out, and everything the window needs to show it.
use crate::{board::{Board, Cue}, chain::*, check::{self, Report}, dsp::*, io::*, settings::*, usbmic::UsbMic, tone::BANDS};
use anyhow::{Result, bail};
use arc_swap::ArcSwap;
use parking_lot::Mutex;
use rtrb::{Consumer, Producer, RingBuffer};
use serde::Serialize;
use std::{path::Path, sync::{Arc, atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::*}}, thread, time::{Duration, Instant}};

pub const TAKE_SECONDS: usize = 30;
const TAKE_MAX: usize = 48_000 * TAKE_SECONDS;

#[derive(Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub running: bool, pub input: String, pub input_name: String, pub output: String, pub output_name: String,
    /// What to select in Discord, OBS or a game.
    pub mic_name: String, pub error: Option<String>, pub notice: Option<String>,
}

/// One 10 ms step of the level history.
#[derive(Clone, Copy, Serialize)]
pub struct Step(pub f32, pub f32, pub f32);

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Listen { Off, Live, Take }

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub steps: Vec<Step>, pub read: Readings, pub load: f32, pub gaps: u32, pub latency_ms: f32,
    pub listen: Listen, pub original: bool, pub take_len: f32, pub take_pos: f32, pub recording: bool, pub usb_attached: bool, pub usb_streaming: bool, pub silent: bool,
    /// Sounds on their way out, with how far along they are.
    pub playing: Vec<(String, f32)>, pub file: Option<f32>,
    /// Push to talk is holding the mic shut, or you are talking into a muted mic.
    pub held: bool, pub muted_talk: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "phase")]
pub enum Check { Idle, Quiet { progress: f32 }, Talk { progress: f32, heard: bool }, Working, Done { report: Report, sound: Box<Sound> }, Failed { why: String } }

#[derive(Default)]
struct Recorder { buf: Vec<f32>, limit: usize }

struct Shared {
    sound: ArcSwap<Sound>, devices: ArcSwap<Devices>, epoch: AtomicU32,
    on: AtomicBool, mute: AtomicBool, original: AtomicBool, listen: AtomicU8, quit: AtomicBool,
    reserve: Arc<AtomicU32>, status: Mutex<Status>, list: Mutex<DeviceList>,
    steps: Mutex<Vec<Step>>, read: Mutex<Readings>, take_read: Mutex<Readings>, load: AtomicU32, gaps: AtomicU32, silent: AtomicBool,
    rec: Mutex<Option<Recorder>>, take: ArcSwap<Vec<f32>>, take_pos: AtomicU32,
    check: Mutex<Check>, vad: AtomicU32, voice: Mutex<Option<[f32; BANDS]>>, forget: AtomicBool,
    board: Board, held: AtomicBool, remind: AtomicBool, muted_talk: AtomicBool,
    monitor: Mutex<Producer<f32>>, me: Mutex<Producer<f32>>, usb: Mutex<Option<UsbMic>>, usb_in: Mutex<Option<Producer<f32>>>,
}

pub struct Engine { s: Arc<Shared> }

fn f(a: &AtomicU32) -> f32 { f32::from_bits(a.load(Relaxed)) }
fn set(a: &AtomicU32, v: f32) { a.store(v.to_bits(), Relaxed); }

impl Engine {
    pub fn start(sound: Sound, devices: Devices, voice: Option<[f32; BANDS]>) -> Self {
        let (mon_tx, mon_rx) = RingBuffer::new(48_000);
        let (me_tx, me_rx) = RingBuffer::new(48_000);
        let devices = devices.sanitized();
        let s = Arc::new(Shared {
            reserve: Arc::new(AtomicU32::new(reserve_samples(&devices))),
            sound: ArcSwap::from_pointee(sound.sanitized()), devices: ArcSwap::from_pointee(devices), epoch: AtomicU32::new(0),
            on: true.into(), mute: false.into(), original: false.into(), listen: 0.into(), quit: false.into(),
            status: Default::default(), list: Mutex::new(list().unwrap_or_default()),
            steps: Default::default(), read: Default::default(), take_read: Default::default(), load: 0.into(), gaps: 0.into(), silent: false.into(),
            rec: Default::default(), take: ArcSwap::from_pointee(vec![]), take_pos: 0.into(),
            check: Mutex::new(Check::Idle), vad: 0.into(), voice: Mutex::new(voice), forget: false.into(),
            board: Default::default(), held: false.into(), remind: false.into(), muted_talk: false.into(),
            monitor: Mutex::new(mon_tx), me: Mutex::new(me_tx), usb: Default::default(), usb_in: Default::default(),
        });
        let spawn = |n: &str, f: Box<dyn FnOnce() + Send>| { let _ = thread::Builder::new().name(n.into()).spawn(f); };
        let a = s.clone(); spawn("hush-live", Box::new(move || live(&a)));
        let a = s.clone(); spawn("hush-watch", Box::new(move || watch(&a)));
        let a = s.clone(); spawn("hush-listen", Box::new(move || listen(&a, mon_rx)));
        let a = s.clone(); spawn("hush-sounds", Box::new(move || sounds(&a, me_rx)));
        Self { s }
    }

    pub fn ears(&self) -> Ears { Ears(Some(self.s.clone())) }
    pub fn sound(&self) -> Sound { (**self.s.sound.load()).clone() }
    pub fn set_sound(&self, v: Sound) { self.s.sound.store(Arc::new(v.sanitized())); }
    pub fn devices(&self) -> Devices { (**self.s.devices.load()).clone() }
    pub fn set_devices(&self, d: Devices) {
        let d = d.sanitized(); let old = self.s.devices.load();
        self.s.reserve.store(reserve_samples(&d), Relaxed);
        let reopen = (&old.input, &old.output, &old.reference, old.raw_mode) != (&d.input, &d.output, &d.reference, d.raw_mode);
        self.s.devices.store(Arc::new(d));
        if reopen { self.s.epoch.fetch_add(1, SeqCst); }
    }
    pub fn restart(&self) { self.s.epoch.fetch_add(1, SeqCst); }
    pub fn list(&self) -> DeviceList { self.s.list.lock().clone() }
    pub fn status(&self) -> Status { self.s.status.lock().clone() }
    pub fn set_on(&self, v: bool) { self.s.on.store(v, Relaxed); }
    pub fn is_on(&self) -> bool { self.s.on.load(Relaxed) }
    pub fn set_mute(&self, v: bool) { self.s.mute.store(v, Relaxed); }
    /// Push to talk and push to mute. Takes effect on what you say from now on, so nothing slips out or gets cut.
    pub fn set_held(&self, v: bool) { self.s.held.store(v, Relaxed); }
    /// Warn in the headphones when someone talks into a muted mic.
    pub fn set_reminder(&self, v: bool) { self.s.remind.store(v, Relaxed); }
    pub fn is_held(&self) -> bool { self.s.held.load(Relaxed) }
    pub fn board(&self) -> &Board { &self.s.board }
    pub fn is_muted(&self) -> bool { self.s.mute.load(Relaxed) }
    pub fn set_listen(&self, l: Listen) { self.s.listen.store(match l { Listen::Off => 0, Listen::Live => 1, Listen::Take => 2 }, Relaxed); }
    /// Before/after switch. Only you hear it: apps keep getting the clean voice.
    pub fn set_original(&self, v: bool) { self.s.original.store(v, Relaxed); }
    pub fn forget_voice(&self) { *self.s.voice.lock() = None; self.s.forget.store(true, Relaxed); }
    pub fn voice(&self) -> Option<[f32; BANDS]> { *self.s.voice.lock() }

    pub fn record_take(&self) { self.set_listen(Listen::Off); *self.s.rec.lock() = Some(Recorder { buf: Vec::with_capacity(TAKE_MAX), limit: TAKE_MAX }); }
    pub fn stop_take(&self) -> f32 { keep(&self.s); self.s.take.load().len() as f32 / SR }

    /// Writes the last test recording, untouched and cleaned, next to each other.
    pub fn export_take(&self, clean: &Path) -> Result<()> {
        let take = self.s.take.load_full();
        if take.is_empty() { bail!("There is no test recording yet."); }
        let s = self.sound(); let mut c = Chain::new(true);
        if let Some(v) = self.voice() { c.tone.restore(v); }
        let mut x = (*take).clone(); let n = x.len(); x.resize(n + 9600, 0.0);
        let mut out = Vec::with_capacity(x.len());
        for h in x.chunks_exact(HOP) { let mut b: Hop = h.try_into().unwrap(); c.run(&mut b, &[0.0; HOP], &s, true, false); out.extend_from_slice(&b); }
        let d = c.delay();
        let spec = hound::WavSpec { channels: 1, sample_rate: 48_000, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let write = |p: &Path, v: &[f32]| -> Result<()> { let mut w = hound::WavWriter::create(p, spec)?; for s in v { w.write_sample((s.clamp(-1.0, 1.0) * 8_388_607.0) as i32)?; } w.finalize()?; Ok(()) };
        write(clean, &out[d..(d + n).min(out.len())])?;
        let stem = clean.file_stem().and_then(|s| s.to_str()).unwrap_or("Hush");
        write(&clean.with_file_name(format!("{stem} (original).wav")), &take)
    }

    pub fn check(&self) -> Check { self.s.check.lock().clone() }
    pub fn cancel_check(&self) { *self.s.check.lock() = Check::Idle; *self.s.rec.lock() = None; }
    pub fn start_check(&self) {
        let s = self.s.clone();
        self.set_listen(Listen::Off);
        *s.check.lock() = Check::Quiet { progress: 0.0 };
        thread::spawn(move || {
            let grab = |secs: f32, talk: bool| -> Option<Vec<f32>> {
                let limit = 48_000 * 25;
                *s.rec.lock() = Some(Recorder { buf: Vec::with_capacity(limit), limit });
                let (mut spoken, begin) = (0.0, Instant::now());
                loop {
                    thread::sleep(Duration::from_millis(50));
                    if matches!(*s.check.lock(), Check::Idle) { return None; }
                    let t = begin.elapsed().as_secs_f32();
                    let heard = f(&s.vad) > 0.5;
                    if heard { spoken += 0.05; }
                    let p = if talk { spoken / secs } else { t / secs };
                    *s.check.lock() = if talk { Check::Talk { progress: p.min(1.0), heard } } else { Check::Quiet { progress: p.min(1.0) } };
                    if p >= 1.0 || t > 22.0 { let b = s.rec.lock().take()?.buf; return (p >= 0.5 && b.len() > 24_000).then_some(b).or(Some(vec![])); }
                }
            };
            let Some(quiet) = grab(3.0, false) else { return };
            if quiet.is_empty() { *s.check.lock() = Check::Failed { why: "No sound is coming from this microphone. Pick another one, or check that Windows allows apps to use it.".into() }; return; }
            let Some(talk) = grab(5.0, true) else { return };
            if talk.is_empty() { *s.check.lock() = Check::Failed { why: "Hush could not hear you talking. Move closer, or check that the right microphone is selected.".into() }; return; }
            *s.check.lock() = Check::Working;
            let report = check::analyze(&quiet, &talk);
            let sound = check::recommend(&report, &s.sound.load());
            s.take.store(Arc::new(talk));
            *s.voice.lock() = None; s.forget.store(true, Relaxed);
            *s.check.lock() = Check::Done { report, sound: Box::new(sound) };
        });
    }

    /// Port the software microphone listens on, once something has started it.
    pub fn usb_port(&self) -> Option<u16> { self.s.usb.lock().as_ref().map(|u| u.port) }
    pub fn usb_attached(&self) -> bool { self.s.usb.lock().as_ref().is_some_and(|u| u.attached.load(Relaxed)) }
    pub fn start_usb(&self) -> Result<u16> {
        let mut u = self.s.usb.lock();
        if let Some(u) = &*u { return Ok(u.port); }
        let (tx, rx) = RingBuffer::new(48_000);
        // A fixed port keeps the same microphone after a restart; fall back if something else has it.
        let start = |rx, p| UsbMic::start(rx, self.s.reserve.clone(), p);
        let mic = match std::net::TcpListener::bind(("127.0.0.1", 47_810)) { Ok(l) => { drop(l); start(rx, 47_810)? } Err(_) => start(rx, 0)? };
        let port = mic.port;
        *u = Some(mic); *self.s.usb_in.lock() = Some(tx);
        Ok(port)
    }
    pub fn stop_usb(&self) { *self.s.usb_in.lock() = None; *self.s.usb.lock() = None; }

    pub fn frame(&self) -> Frame {
        let s = &self.s; let d = s.devices.load();
        let l = match s.listen.load(Relaxed) { 1 => Listen::Live, 2 => Listen::Take, _ => Listen::Off };
        let read = if l == Listen::Take { s.take_read.lock().clone() } else { s.read.lock().clone() };
        let rec = s.rec.lock().as_ref().map(|r| r.buf.len());
        let usb = s.usb.lock();
        Frame {
            latency_ms: read.delay_ms + crate::board::Out::DELAY as f32 / 48.0 + d.buffer + 10.0,
            steps: std::mem::take(&mut *s.steps.lock()), read, load: f(&s.load), listen: l, original: s.original.load(Relaxed),
            gaps: s.gaps.load(Relaxed) + usb.as_ref().map_or(0, |u| u.gaps.load(Relaxed)),
            take_len: rec.unwrap_or_else(|| s.take.load().len()) as f32 / SR, take_pos: f(&s.take_pos), recording: rec.is_some() && matches!(*s.check.lock(), Check::Idle | Check::Done { .. } | Check::Failed { .. }),
            usb_attached: usb.as_ref().is_some_and(|u| u.attached.load(Relaxed)), usb_streaming: usb.as_ref().is_some_and(|u| u.streaming.load(Relaxed)), silent: s.silent.load(Relaxed),
            playing: s.board.playing(), file: s.board.recorded(), held: s.held.load(Relaxed), muted_talk: s.muted_talk.load(Relaxed),
        }
    }
}
/// Your headphones, for parts of Hush that play sound without touching the live path.
pub struct Ears(Option<Arc<Shared>>);
impl Ears {
    /// Nothing to listen on, for work without sound devices.
    pub fn none() -> Self { Self(None) }
    pub fn device(&self) -> Option<String> { let s = self.0.as_ref()?; let d = s.devices.load(); s.list.lock().speakers(&d.monitor).map(|d| d.id.clone()) }
    pub fn gain(&self) -> f32 { self.0.as_ref().map_or(0.0, |s| s.devices.load().monitor_gain) }
    pub fn reserve(&self) -> Arc<AtomicU32> { self.0.as_ref().map_or_else(Default::default, |s| s.reserve.clone()) }
}
impl Drop for Engine { fn drop(&mut self) { self.s.quit.store(true, Relaxed); } }

fn keep(s: &Shared) { if let Some(r) = s.rec.lock().take() && r.buf.len() > 4800 { s.take.store(Arc::new(r.buf)); } }

/// Notices devices coming and going, and restarts the live path only when that matters.
fn watch(s: &Shared) {
    while !s.quit.load(Relaxed) {
        thread::sleep(Duration::from_millis(1000));
        let Ok(now) = list() else { continue };
        let mut old = s.list.lock();
        if *old == now { continue; }
        let d = s.devices.load();
        let route = |l: &DeviceList| (l.input(&d.input).map(|d| d.id.clone()), target(l, &d), l.speakers(&d.reference).map(|d| d.id.clone()));
        let moved = route(&old) != route(&now);
        *old = now; drop(old);
        if moved { s.epoch.fetch_add(1, SeqCst); }
    }
}

/// Where the clean voice goes: Hush's own mic, a chosen device, or a virtual cable if there is one.
fn target(l: &DeviceList, d: &Devices) -> Option<(String, String)> {
    let hush = || (HUSH_MIC.to_string(), "Hush".to_string());
    if d.output == HUSH_MIC { return Some(hush()); }
    if !d.output.is_empty() { return l.outputs.iter().find(|o| o.id == d.output).map(|o| (o.id.clone(), o.name.clone())); }
    if l.inputs.iter().any(|i| i.kind == Kind::Hush) { return Some(hush()); }
    l.cable().map(|o| (o.id.clone(), o.name.clone()))
}

fn live(s: &Shared) {
    crate::audio_thread();
    let mut chain = Chain::new(false);
    if let Some(v) = *s.voice.lock() { chain.tone.restore(v); }
    while !s.quit.load(Relaxed) {
        let epoch = s.epoch.load(SeqCst);
        if let Err(e) = session(s, &mut chain, epoch) {
            let mut st = s.status.lock(); st.running = false; st.error = Some(friendly(&e)); drop(st);
            log::warn!("live: {e:#}");
            for _ in 0..10 { if s.epoch.load(SeqCst) == epoch && !s.quit.load(Relaxed) { thread::sleep(Duration::from_millis(100)); } }
        }
    }
}

fn friendly(e: &anyhow::Error) -> String {
    let t = format!("{e:#}");
    if t.contains("0x80070005") { "Windows is blocking the microphone. Allow desktop apps in Settings, Privacy, Microphone.".into() }
    else if t.contains("0x8889000A") { "Another app has taken exclusive control of the microphone.".into() }
    else if t.contains("0x88890004") { "The microphone was unplugged. Waiting for it to come back.".into() }
    else { t }
}

fn session(s: &Shared, chain: &mut Chain, epoch: u32) -> Result<()> {
    let d = s.devices.load_full(); let l = s.list.lock().clone();
    let Some(mic) = l.input(&d.input) else { bail!("{}", if d.input.is_empty() { "No microphone found. Plug one in and Hush will pick it up." } else { "The selected microphone is not connected." }) };
    let out = target(&l, &d);
    // The microphone other apps should pick is the far end of the cable.
    let mic_name = match &out {
        Some((id, _)) if id == HUSH_MIC => "Hush".to_string(),
        Some((id, n)) => { let o = l.outputs.iter().find(|o| &o.id == id); match o { Some(o) if o.maker.starts_with("CABLE In") => "CABLE Output".into(), Some(o) if o.kind == Kind::Real => String::new(), _ => n.clone() } }
        None => String::new(),
    };
    if mic.maker == mic_name && !mic_name.is_empty() { bail!("This microphone is the other end of the cable your clean voice goes into, so Hush would hear itself. Pick your real microphone."); }
    let mut cap = Capture::open(&mic.id, d.raw_mode, false)?;
    let (mut to, player) = match &out {
        Some((id, _)) if id != HUSH_MIC => { let (tx, rx) = RingBuffer::new(48_000); (Some(tx), Some(Player::start(id.clone(), rx, s.reserve.clone()))) }
        _ => (None, None),
    };
    *s.status.lock() = Status { running: true, input: mic.id.clone(), input_name: mic.name.clone(), output: out.as_ref().map(|o| o.0.clone()).unwrap_or_default(), output_name: out.map(|o| o.1).unwrap_or_default(), mic_name, error: None, notice: None };

    let speakers = l.speakers(&d.reference).map(|d| d.id.clone());
    let mut far: Option<(Consumer<f32>, Loopback)> = None;
    let mut level: Option<HardwareLevel> = None;
    let (mut talk, mut told) = (0u32, 0u32); let mut last = crate::board::Out::new(); let mut me: Hop = [0.0; HOP];
    let mut fifo: Vec<f32> = Vec::with_capacity(48_000);
    let (mut load, mut slow, mut quiet, mut clips, mut hop_no, mut dead) = (0f32, 0u32, 0u32, 0f32, 0u32, 0u32);
    while !s.quit.load(Relaxed) && s.epoch.load(SeqCst) == epoch {
        if cap.wait(200) { dead = 0; } else { dead += 1; if dead > 15 { bail!("The microphone stopped sending sound."); } }
        cap.read(s.devices.load().channel, |v| fifo.push(v))?;
        // If the computer froze for a while, skip ahead instead of staying late for the rest of the call.
        if fifo.len() > HOP * 25 { let cut = fifo.len() - HOP * 2; fifo.drain(..cut); s.gaps.fetch_add(1, Relaxed); }
        while fifo.len() >= HOP {
            let begin = Instant::now();
            let sound = s.sound.load();
            let mut x: Hop = [0.0; HOP]; x.copy_from_slice(&fifo[..HOP]); fifo.drain(..HOP);
            let top = peak(&x);
            quiet = if top < 1e-6 { quiet + 1 } else { 0 };
            s.silent.store(quiet > 200, Relaxed);
            if hop_no % 10 == 0 { hardware(&sound, &mic.id, &mut level, &mut clips, s); }
            clips = clips * 0.97 + (top > 0.985) as u8 as f32;
            let g = lin(s.devices.load().input_gain); for v in &mut x { *v *= g; }
            let full = match &mut *s.rec.lock() {
                Some(rec) if rec.buf.len() + HOP <= rec.limit => { rec.buf.extend_from_slice(&x); false }
                rec => rec.is_some(),
            };
            if full && matches!(*s.check.lock(), Check::Idle | Check::Done { .. } | Check::Failed { .. }) { keep(s); }
            if sound.echo.on != far.is_some() {
                far = match (&speakers, sound.echo.on) { (Some(id), true) => { let (tx, rx) = RingBuffer::new(48_000); Some((rx, Loopback::start(id.clone(), tx))) } _ => None };
            }
            let mut reference: Hop = [0.0; HOP];
            if let Some((rx, _)) = &mut far {
                // Speakers and mic drift apart; drop the excess so the reference never falls behind the echo.
                if rx.slots() > HOP * 6 { let n = rx.slots() - HOP * 2; if let Ok(c) = rx.read_chunk(n) { c.commit_all(); } }
                for v in &mut reference { *v = rx.pop().unwrap_or(0.0); }
            }
            if s.forget.swap(false, Relaxed) { chain.tone.forget(); }
            let (on, mute) = (s.on.load(Relaxed), s.mute.load(Relaxed));
            chain.run(&mut x, &reference, &sound, on, mute || s.held.load(Relaxed));
            talk = if !mute { 0 } else if chain.read.vad > 0.7 { (talk + 3).min(400) } else { talk.saturating_sub(1) };
            told = told.saturating_sub(1);
            s.muted_talk.store(talk > 240, Relaxed);
            if talk > 240 && told == 0 && s.remind.load(Relaxed) { told = 1500; s.board.cue(Cue::StillMuted); }
            if s.listen.load(Relaxed) == 1 && let Some(mut m) = s.monitor.try_lock() {
                let g = lin(s.devices.load().monitor_gain);
                for v in if s.original.load(Relaxed) { &chain.original } else { &x } { let _ = m.push(v * g); }
            }
            s.board.mix(&mut x, &mut me, &mut last, if on { sound.limiter.ceiling } else { -0.1 }, mute);
            if s.board.wanted() && let Some(mut m) = s.me.try_lock() { let g = lin(s.devices.load().monitor_gain); for v in &me { let _ = m.push(v * g); } }
            s.board.keep(&x);
            if let Some(t) = &mut to { for v in x { let _ = t.push(v); } }
            if let Some(mut u) = s.usb_in.try_lock() && let Some(u) = &mut *u { for v in x { let _ = u.push(v); } }
            set(&s.vad, chain.read.vad);
            if s.listen.load(Relaxed) != 2 { note(s, chain, &x); }
            if let Some(mut r) = s.read.try_lock() { r.clone_from(&chain.read); }
            if let Some(p) = &player { s.gaps.store(p.gaps.load(Relaxed), Relaxed); }
            hop_no += 1;
            if hop_no % 500 == 0 && chain.tone.n > 100.0 && let Some(mut v) = s.voice.try_lock() { *v = Some(chain.tone.avg); }
            let ms = begin.elapsed().as_secs_f32() * 1000.0;
            load += (ms / 10.0 - load) * 0.02; set(&s.load, load);
            // A hitch is worse than slightly less cleaning: step down to the light model on a struggling PC.
            slow = if load > 0.8 { slow + 1 } else { 0 };
            if slow > 200 && sound.noise.engine == NoiseEngine::Best {
                let mut n = (**sound).clone(); n.noise.engine = NoiseEngine::Light; s.sound.store(Arc::new(n)); slow = 0;
                s.status.lock().notice = Some("Your PC was struggling, so Hush switched noise removal to the Light model.".into());
            }
        }
    }
    if let Some(p) = player { p.stop(); }
    Ok(())
}

fn note(s: &Shared, c: &Chain, x: &Hop) {
    if let Some(mut st) = s.steps.try_lock() {
        // With no window open nobody collects these, so keep only the latest few seconds.
        if st.len() > 800 { st.drain(..400); }
        st.push(Step(peak(&c.original), peak(x), c.read.auto_gain + c.read.shout));
    }
}

/// Optional: when the mic itself distorts, no software can undo it, so turn the mic down in Windows.
fn hardware(sound: &Sound, id: &str, level: &mut Option<HardwareLevel>, clips: &mut f32, s: &Shared) {
    if !(sound.auto_gain.on && sound.auto_gain.hardware) { *level = None; return; }
    if level.is_none() { *level = HardwareLevel::open(id).ok(); }
    if *clips > 2.0 && let Some(l) = level {
        *clips = 0.0;
        if let Ok(to) = l.lower(2.0) { s.status.lock().notice = Some(format!("Your mic was distorting, so Hush lowered its Windows level to {to:.0} dB.")); }
    }
}

/// Your headphones: either the live voice, or the test recording on repeat while you move sliders.
fn listen(s: &Shared, mut rx: Consumer<f32>) {
    crate::audio_thread();
    let mut chain: Option<Chain> = None;
    while !s.quit.load(Relaxed) {
        if s.listen.load(Relaxed) == 0 { thread::sleep(Duration::from_millis(30)); chain = None; continue; }
        let find = || { let d = s.devices.load(); s.list.lock().speakers(&d.monitor).map(|d| d.id.clone()) };
        let Some(id) = find() else { s.listen.store(0, Relaxed); continue };
        if let Ok(c) = rx.read_chunk(rx.slots()) { c.commit_all(); }
        let player = Player::start(id.clone(), rx, s.reserve.clone());
        let (mut pos, mut check) = (0usize, Instant::now());
        loop {
            let mode = s.listen.load(Relaxed);
            if mode == 0 || s.quit.load(Relaxed) { break; }
            if check.elapsed() > Duration::from_secs(1) { check = Instant::now(); if find().as_ref() != Some(&id) { break; } }
            if mode == 1 { chain = None; pos = 0; thread::sleep(Duration::from_millis(20)); continue; }
            let take = s.take.load_full();
            if take.is_empty() { s.listen.store(0, Relaxed); break; }
            let ahead = { let m = s.monitor.lock(); m.buffer().capacity() - m.slots() };
            if ahead > s.reserve.load(Relaxed) as usize + HOP * 3 { thread::sleep(Duration::from_millis(3)); continue; }
            let c = chain.get_or_insert_with(|| { let mut c = Chain::new(true); if let Some(v) = *s.voice.lock() { c.tone.restore(v); } c });
            let mut x: Hop = [0.0; HOP];
            for (i, v) in x.iter_mut().enumerate() { *v = take.get(pos + i).copied().unwrap_or(0.0); }
            pos += HOP;
            // A short breath between repeats.
            if pos > take.len() + 24_000 { pos = 0; }
            c.run(&mut x, &[0.0; HOP], &s.sound.load(), true, false);
            let g = lin(s.devices.load().monitor_gain);
            { let mut m = s.monitor.lock(); for v in if s.original.load(Relaxed) { &c.original } else { &x } { let _ = m.push(v * g); } }
            set(&s.take_pos, (pos as f32 / take.len() as f32).min(1.0));
            note(s, c, &x);
            s.take_read.lock().clone_from(&c.read);
        }
        rx = match player.stop() { Some(r) => r, None => return };
    }
}

/// Plays soundboard sounds and signals in your headphones. The device is only open while there is something to play.
fn sounds(s: &Shared, mut rx: Consumer<f32>) {
    while !s.quit.load(Relaxed) {
        thread::sleep(Duration::from_millis(10));
        if !s.board.wanted() { continue; }
        let find = || { let d = s.devices.load(); s.list.lock().speakers(&d.monitor).map(|d| d.id.clone()) };
        let Some(id) = find() else { continue };
        let player = Player::start(id.clone(), rx, s.reserve.clone());
        while s.board.wanted() && !s.quit.load(Relaxed) && find().as_ref() == Some(&id) { s.board.ready.store(player.ok.load(Relaxed), Relaxed); thread::sleep(Duration::from_millis(20)); }
        s.board.ready.store(false, Relaxed);
        rx = match player.stop() { Some(r) => r, None => return };
        if let Ok(c) = rx.read_chunk(rx.slots()) { c.commit_all(); }
    }
}
