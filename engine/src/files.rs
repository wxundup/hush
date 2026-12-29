//! Cleans sound files. The slow part, noise and echo removal, runs on several processor cores and is kept,
//! so changing the level, tone or voice afterwards only repeats the fast part. Listening runs the live
//! path from the playhead instead, so every change is heard at once.
use crate::{chain::{Chain, Readings, Settled}, check::{self, Report}, clip, dsp::*, engine::Ears, io::Player, save, settings::*};
use anyhow::{Result, bail};
use arc_swap::ArcSwap;
use parking_lot::Mutex;
use rtrb::RingBuffer;
use serde::Serialize;
use std::{fs::File, os::windows::fs::{FileExt, OpenOptionsExt}, path::{Path, PathBuf}, sync::{Arc, OnceLock, atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*}}, thread, time::{Duration, Instant}};

const MAX_HOURS: usize = 4;
/// Hops in one piece of the slow part, and how much sound before it the models hear first.
const PIECE: usize = 2000;
const WARM: usize = 400;
const BREAK: usize = 30;

/// Sound on disk that Windows deletes as soon as Hush lets go of it, even after a crash.
struct Pcm(File);
impl Pcm {
    fn new(dir: &Path) -> Result<Self> {
        static N: AtomicU32 = AtomicU32::new(0);
        std::fs::create_dir_all(dir)?;
        let p = dir.join(format!("{}-{}.tmp", std::process::id(), N.fetch_add(1, Relaxed)));
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        Ok(Self(File::options().read(true).write(true).create(true).truncate(true).custom_flags(DELETE_ON_CLOSE).open(p)?))
    }
    /// Silence before the start and after the end.
    fn read(&self, at: usize, out: &mut [f32]) -> Result<()> {
        out.fill(0.0);
        let b = unsafe { std::slice::from_raw_parts_mut(out.as_mut_ptr() as *mut u8, out.len() * 4) }; let mut n = 0;
        while n < b.len() { match self.0.seek_read(&mut b[n..], at as u64 * 4 + n as u64)? { 0 => break, k => n += k } }
        Ok(())
    }
    fn write(&self, at: usize, x: &[f32]) -> Result<()> {
        let b = unsafe { std::slice::from_raw_parts(x.as_ptr() as *const u8, x.len() * 4) }; let mut n = 0;
        while n < b.len() { n += self.0.seek_write(&b[n..], at as u64 * 4 + n as u64)?; }
        Ok(())
    }
}

#[derive(Clone, PartialEq)]
enum Phase { Waiting, Loading, Ready, Failed(String) }
struct Raw { pcm: Pcm, len: usize, peaks: Vec<f32>, whole: bool }
impl Raw { fn hops(&self) -> usize { self.len.div_ceil(HOP) } }
/// The slow part: what it was made with, which pieces are finished, and their ends, for blending into each other.
struct Front { key: Sound, done: Vec<bool>, taken: Vec<bool>, ends: Vec<Option<(Hop, Hop)>> }

struct Item {
    id: String, name: String, path: PathBuf, phase: Mutex<Phase>, loaded: AtomicU32, raw: OnceLock<Raw>,
    sound: ArcSwap<Sound>, version: AtomicU32, touched: Mutex<Instant>, report: Mutex<Option<Report>>, tunes: AtomicU32,
    front: Mutex<Option<Front>>, front_pcm: OnceLock<Pcm>, clean: OnceLock<Pcm>, peaks: Mutex<Vec<f32>>, slow: AtomicUsize, hops: AtomicUsize, finished: AtomicU32,
    /// How level and tone stood at every second, so listening can start anywhere and sound like the saved file.
    settled: Mutex<Vec<Settled>>, gone: AtomicBool,
}
impl Item {
    fn ready(&self) -> bool { *self.phase.lock() == Phase::Ready }
    fn waiting(&self) -> bool { self.ready() && !self.gone.load(Relaxed) && self.finished.load(SeqCst) != self.version.load(SeqCst) }
    fn change(&self, s: Sound) { self.sound.store(Arc::new(s.sanitized())); *self.touched.lock() = Instant::now(); self.version.fetch_add(1, SeqCst); }
    /// The settings as they apply to a file: no speakers to cancel, and hum is already identified.
    fn used(&self) -> Sound {
        let mut s = (**self.sound.load()).clone(); s.echo.on = false; s.auto_gain.hardware = false;
        if s.hum.mains == Mains::Auto && let Some(r) = &*self.report.lock() { if r.hum > 55.0 { s.hum.mains = Mains::Hz60; } else if r.hum > 0.0 { s.hum.mains = Mains::Hz50; } }
        s
    }
    fn fail(&self, e: anyhow::Error) { log::warn!("file: {e:#}"); *self.phase.lock() = Phase::Failed(e.to_string()); }
}
/// Everything the slow part depends on. The rest is left at its default so two of these can be compared.
fn slow_part(s: &Sound) -> Sound { Sound { strength: s.strength, clip: s.clip.clone(), rumble: s.rumble.clone(), hum: s.hum.clone(), noise: s.noise.clone(), room: s.room.clone(), ..Default::default() } }

#[derive(Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Info { pub id: String, pub name: String, pub seconds: f32, pub state: &'static str, pub progress: f32, pub error: Option<String>, pub report: Option<Report>, pub sound: Sound, /** Goes up when Hush itself picked new settings. */ pub tunes: u32 }
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playing { pub id: String, pub on: bool, pub at: f32, pub original: bool, pub read: Option<Readings> }
#[derive(Serialize)]
pub struct Wave { pub raw: Vec<f32>, pub clean: Vec<f32>, pub done: f32 }

struct Shared {
    dir: PathBuf, ears: Ears, items: Mutex<Vec<Arc<Item>>>, chosen: Mutex<String>, quit: AtomicBool,
    play: AtomicBool, at: AtomicU64, seeks: AtomicU32, original: AtomicBool, read: Mutex<Readings>,
}
impl Shared {
    fn find(&self, id: &str) -> Option<Arc<Item>> { self.items.lock().iter().find(|i| i.id == id).cloned() }
    fn current(&self) -> Option<Arc<Item>> { let c = self.chosen.lock().clone(); self.find(&c) }
    fn next(&self) -> Option<Arc<Item>> { self.current().filter(|i| i.waiting()).or_else(|| self.items.lock().iter().find(|i| i.waiting()).cloned()) }
    /// The file you are looking at goes first.
    fn better(&self, than: &Item) -> bool { self.current().is_some_and(|c| c.id != than.id && c.waiting()) }
}

pub struct Files { s: Arc<Shared> }
impl Files {
    pub fn start(dir: PathBuf, ears: Ears) -> Self {
        let s = Arc::new(Shared { dir, ears, items: Default::default(), chosen: Default::default(), quit: false.into(), play: false.into(), at: 0.into(), seeks: 0.into(), original: false.into(), read: Default::default() });
        for (n, f) in [("hush-files-load", load as fn(&Shared)), ("hush-files-clean", clean), ("hush-files-play", play)] { let a = s.clone(); let _ = thread::Builder::new().name(n.into()).spawn(move || f(&a)); }
        Self { s }
    }
    /// Adds files and starts on them at once. Returns the id of the first one.
    pub fn add(&self, paths: Vec<PathBuf>) -> Option<String> {
        static N: AtomicU32 = AtomicU32::new(1); let mut first = None;
        for path in paths {
            let id = format!("f{}", N.fetch_add(1, Relaxed)); first.get_or_insert(id.clone());
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.s.items.lock().push(Arc::new(Item { id, name, path, phase: Mutex::new(Phase::Waiting), loaded: 0.into(), raw: OnceLock::new(), sound: Default::default(), version: 1.into(), touched: Mutex::new(Instant::now()), report: Default::default(), tunes: 0.into(),
                front: Default::default(), front_pcm: OnceLock::new(), clean: OnceLock::new(), peaks: Default::default(), slow: 0.into(), hops: 0.into(), finished: 0.into(), settled: Default::default(), gone: false.into() }));
        }
        first
    }
    pub fn list(&self) -> Vec<Info> {
        self.s.items.lock().iter().map(|i| {
            let (state, error) = match &*i.phase.lock() { Phase::Waiting | Phase::Loading => ("loading", None), Phase::Failed(e) => ("failed", Some(e.clone())), Phase::Ready => (if i.finished.load(SeqCst) == i.version.load(SeqCst) { "done" } else { "cleaning" }, None) };
            let raw = i.raw.get(); let hops = raw.map_or(1, |r| r.hops());
            let progress = match state { "loading" => f32::from_bits(i.loaded.load(Relaxed)), "done" => 1.0, _ => { let part = |a: &AtomicUsize| (a.load(Relaxed) as f32 / hops as f32).min(1.0); part(&i.slow) * 0.85 + part(&i.hops) * 0.15 } };
            Info { id: i.id.clone(), name: i.name.clone(), seconds: raw.map_or(0.0, |r| r.len as f32 / SR), state, progress: (progress * 200.0).round() / 200.0, error, report: i.report.lock().clone(), sound: (**i.sound.load()).clone(), tunes: i.tunes.load(Relaxed) }
        }).collect()
    }
    pub fn choose(&self, id: &str) { let mut c = self.s.chosen.lock(); if *c != id { self.s.play.store(false, SeqCst); self.s.at.store(0, SeqCst); *c = id.into(); } }
    pub fn remove(&self, id: &str) {
        if *self.s.chosen.lock() == id { self.s.play.store(false, SeqCst); self.s.at.store(0, SeqCst); }
        self.s.items.lock().retain(|i| { if i.id == id { i.gone.store(true, SeqCst); } i.id != id });
    }
    pub fn set_sound(&self, id: &str, s: Sound) { if let Some(i) = self.s.find(id) { i.change(s); } }
    /// Listens to the whole file again and picks its settings.
    pub fn tune(&self, id: &str) -> Result<()> {
        let Some(i) = self.s.find(id) else { return Ok(()) }; let Some(r) = i.raw.get() else { return Ok(()) };
        tune(&i, r)
    }
    pub fn set_playing(&self, on: bool) { self.s.play.store(on, SeqCst); }
    pub fn set_original(&self, v: bool) { self.s.original.store(v, Relaxed); }
    pub fn seek(&self, secs: f32) { self.s.at.store((secs.max(0.0) * SR) as u64, SeqCst); self.s.seeks.fetch_add(1, SeqCst); }
    pub fn playing(&self) -> Playing { let s = &self.s; let on = s.play.load(SeqCst); Playing { id: s.chosen.lock().clone(), on, at: s.at.load(SeqCst) as f32 / SR, original: s.original.load(Relaxed), read: on.then(|| s.read.lock().clone()) } }
    /// The loudest sample in each of `n` steps, before and after, and how much of the cleaned half is current.
    pub fn wave(&self, id: &str, n: usize) -> Option<Wave> {
        let i = self.s.find(id)?; let r = i.raw.get()?; let n = n.clamp(1, 4000);
        let shrink = |v: &[f32]| (0..n).map(|k| { let (a, b) = (k * v.len() / n, ((k + 1) * v.len()).div_ceil(n)); v[a.min(b)..b.min(v.len())].iter().copied().fold(0f32, f32::max) }).collect();
        let clean = shrink(&i.peaks.lock()); let done = if i.waiting() { i.hops.load(Relaxed) as f32 / r.hops() as f32 } else { 1.0 };
        Some(Wave { raw: shrink(&r.peaks), clean, done })
    }
    /// Waits for the cleaning to catch up with the latest settings, then writes the file.
    pub fn save(&self, id: &str, to: &Path) -> Result<()> {
        let Some(i) = self.s.find(id) else { bail!("This file is no longer in the list.") };
        loop {
            if i.gone.load(Relaxed) { bail!("This file is no longer in the list."); }
            if let Phase::Failed(e) = &*i.phase.lock() { bail!("{e}"); }
            let v = i.version.load(SeqCst);
            if i.ready() && i.finished.load(SeqCst) == v && let (Some(r), Some(c)) = (i.raw.get(), i.clean.get()) {
                save::save(to, r.len, &mut |at, x| { if i.version.load(SeqCst) != v { bail!("The settings changed while saving. Save it again.") } c.read(at, x) })?;
                return Ok(());
            }
            thread::sleep(Duration::from_millis(40));
        }
    }
    /// Saves every file as "name (clean).wav" without writing over anything. Returns how many, and what went wrong.
    pub fn save_all(&self, dir: &Path, ext: &str) -> (usize, Vec<String>) {
        let (mut n, mut wrong) = (0, vec![]);
        let all = self.s.items.lock().clone();
        for i in all {
            if matches!(*i.phase.lock(), Phase::Failed(_)) { continue; }
            let stem = Path::new(&i.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let Some(p) = (1..1000).map(|k| dir.join(if k == 1 { format!("{stem} (clean).{ext}") } else { format!("{stem} (clean {k}).{ext}") })).find(|p| !p.exists()) else { continue };
            match self.save(&i.id, &p) { Ok(()) => n += 1, Err(e) => wrong.push(format!("{}: {e}", i.name)) }
        }
        (n, wrong)
    }
}
impl Drop for Files { fn drop(&mut self) { self.s.quit.store(true, SeqCst); self.s.play.store(false, SeqCst); } }

/// Cleaning a file must never take time from the live mic or a game.
fn background() { crate::flush_denormals(); unsafe { use windows::Win32::System::Threading::*; let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); } }

fn load(s: &Shared) {
    background();
    while !s.quit.load(Relaxed) {
        let Some(i) = s.items.lock().iter().find(|i| *i.phase.lock() == Phase::Waiting).cloned() else { thread::sleep(Duration::from_millis(50)); continue };
        *i.phase.lock() = Phase::Loading;
        let r = (|| {
            let pcm = Pcm::new(&s.dir)?; let (mut len, mut peaks, mut part) = (0usize, Vec::<f32>::new(), 0usize);
            let whole = clip::decode(&i.path, &mut |x| {
                if i.gone.load(Relaxed) || s.quit.load(Relaxed) { bail!("Removed."); }
                if len + x.len() > MAX_HOURS * 3600 * 48_000 { bail!("This file is longer than {MAX_HOURS} hours."); }
                pcm.write(len, x)?; len += x.len();
                for v in x { if part == 0 { peaks.push(0.0); } if let Some(p) = peaks.last_mut() { *p = p.max(v.abs()); } part = (part + 1) % HOP; }
                Ok(())
            }, &|p| i.loaded.store((p * 0.95).to_bits(), Relaxed))?;
            if len < 4800 { bail!("This file is too short to clean."); }
            if peaks.iter().all(|p| *p < 1e-5) { bail!("This file is completely silent."); }
            *i.peaks.lock() = vec![0.0; peaks.len()];
            let _ = i.front_pcm.set(Pcm::new(&s.dir)?); let _ = i.clean.set(Pcm::new(&s.dir)?);
            let r = Raw { pcm, len, peaks, whole }; tune(&i, &r)?; let _ = i.raw.set(r); Ok(())
        })();
        match r { Ok(()) => *i.phase.lock() = Phase::Ready, Err(e) => i.fail(e) }
    }
}

/// Finds the quietest moments and the half minute with the most speech, and tunes to them like the mic check does.
fn tune(i: &Item, r: &Raw) -> Result<()> {
    let mut b = vec![0f32; 48_000]; let mut loud = Vec::with_capacity(r.hops());
    for at in (0..r.len).step_by(b.len()) { r.pcm.read(at, &mut b)?; let n = (r.len - at).min(b.len()); loud.extend(b[..n].chunks(HOP).map(|h| pow_db(power(h)))); }
    // Digital silence says nothing about the room.
    let mut real: Vec<f32> = loud.iter().copied().filter(|v| *v > -95.0).collect(); real.sort_by(f32::total_cmp);
    let at = |p: f32| real.get((real.len().saturating_sub(1) as f32 * p) as usize).copied().unwrap_or(-95.0);
    let (floor, top) = (at(0.05), at(0.95));
    let secs: Vec<&[f32]> = loud.chunks(100).filter(|c| c.len() == 100 || loud.len() < 100).collect();
    let mut order: Vec<usize> = (0..secs.len()).filter(|&k| secs[k].iter().all(|v| *v > -95.0)).collect();
    order.sort_by(|a, b| { let m = |k: usize| secs[k].iter().sum::<f32>(); m(*a).total_cmp(&m(*b)) });
    let take = |from: &[usize]| -> Result<Vec<f32>> { let mut out = vec![0f32; from.len() * 48_000]; for (o, k) in out.chunks_exact_mut(48_000).zip(from) { r.pcm.read(k * 48_000, o)?; }
        // The last second of a file is rarely a full one, and the silence after it is not part of the recording.
        if from.last().is_some_and(|k| (k + 1) * 48_000 > r.len) { out.truncate(out.len() - ((from[from.len() - 1] + 1) * 48_000 - r.len)); } Ok(out) };
    let quiet = take(&order[..order.len().min(3)])?;
    let talks: Vec<usize> = secs.iter().map(|c| c.iter().filter(|v| **v > top - 20.0).count()).collect(); let span = secs.len().min(30);
    let best = (0..=secs.len() - span).max_by_key(|&k| (talks[k..k + span].iter().sum::<usize>(), std::cmp::Reverse(k))).unwrap_or(0);
    let talk = take(&(best..best + span).collect::<Vec<_>>())?;
    let mut report = check::analyze_file(if quiet.is_empty() { &talk } else { &quiet }, &talk, floor);
    if !r.whole { report.notes.insert(0, check::Note { id: "end", level: 2, text: "The end of this file is missing or damaged. Hush cleaned everything it could read.".into() }); }
    let sound = check::recommend(&report, &i.sound.load());
    *i.report.lock() = Some(report); i.settled.lock().clear(); i.change(sound); i.tunes.fetch_add(1, SeqCst); Ok(())
}

fn clean(s: &Shared) {
    background();
    while !s.quit.load(Relaxed) {
        let Some(i) = s.next() else { thread::sleep(Duration::from_millis(30)); continue };
        // While a slider moves, only the preview has to follow.
        if i.touched.lock().elapsed() < Duration::from_millis(200) { thread::sleep(Duration::from_millis(20)); continue; }
        if let Err(e) = render(s, &i) { i.fail(e); }
    }
}

fn render(s: &Shared, i: &Item) -> Result<()> {
    let (Some(raw), Some(mid), Some(out)) = (i.raw.get(), i.front_pcm.get(), i.clean.get()) else { return Ok(()) };
    let key = slow_part(&i.used()); let n = raw.hops().div_ceil(PIECE);
    { let mut f = i.front.lock(); if f.as_ref().is_none_or(|f| f.key != key) { *f = Some(Front { key: key.clone(), done: vec![false; n], taken: vec![], ends: vec![None; n] }); } if let Some(f) = &mut *f { f.taken = f.done.clone(); i.slow.store(f.done.iter().filter(|d| **d).count() * PIECE, Relaxed); } }
    let stop = AtomicBool::new(false); let wrong = Mutex::new(None);
    // Half the threads, so the PC stays pleasant to use.
    let hands = thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 8);
    thread::scope(|sc| {
        for _ in 0..hands { sc.spawn(|| { background(); if let Err(e) = pieces(i, raw, mid, &key, &stop) { wrong.lock().get_or_insert(e); } }); }
        let r = finish(s, i, raw, mid, out, &key, &wrong); stop.store(true, SeqCst); r
    })
}

/// The slow part. Each piece first hears a few seconds from before it, and neighbours blend for 10 ms where they meet.
fn pieces(i: &Item, raw: &Raw, mid: &Pcm, key: &Sound, stop: &AtomicBool) -> Result<()> {
    let hops = raw.hops();
    loop {
        let k = { let mut f = i.front.lock(); let Some(f) = &mut *f else { return Ok(()) }; let Some(k) = f.taken.iter().position(|t| !t) else { return Ok(()) }; f.taken[k] = true; k };
        let (a, b) = (k * PIECE, ((k + 1) * PIECE).min(hops)); let need = (b - a + 1) * HOP;
        let mut c = Chain::new(true); let mut x: Hop = [0.0; HOP]; let quiet: Hop = [0.0; HOP];
        // The first piece has nothing before it, so it hears its own beginning.
        let warm = if k == 0 { 0..WARM.min(hops) } else { a - WARM.min(a)..a };
        for h in warm { if stop.load(Relaxed) { return Ok(()); } raw.pcm.read(h * HOP, &mut x)?; c.front(&mut x, &quiet, key); }
        // Jumping from there back to the start is a break, so let its last sounds die away first.
        if k == 0 { for _ in 0..BREAK { x.fill(0.0); c.front(&mut x, &quiet, key); } }
        if let Some(e) = &c.spectral.error { bail!("{e}"); }
        let late = c.front_delay(); let mut out = Vec::with_capacity(need + late + HOP); let mut h = a;
        while out.len() < need + late { if stop.load(Relaxed) { return Ok(()); } raw.pcm.read(h * HOP, &mut x)?; c.front(&mut x, &quiet, key); out.extend_from_slice(&x); h += 1; if h <= b { i.slow.fetch_add(1, Relaxed); } }
        let y = &out[late..late + need]; let end = |at: usize| -> Hop { let mut h: Hop = [0.0; HOP]; h.copy_from_slice(&y[at..at + HOP]); h };
        mid.write((a + 1) * HOP, &y[HOP..need - HOP])?;
        let mut f = i.front.lock(); let Some(f) = &mut *f else { return Ok(()) }; f.ends[k] = Some((end(0), end(need - HOP)));
        for j in [k, k + 1] {
            if j >= f.ends.len() { continue; }
            let before = if j == 0 { None } else { match &f.ends[j - 1] { Some(e) => Some(e.1), None => continue } };
            let Some((head, _)) = &f.ends[j] else { continue }; let mut m = *head;
            if let Some(p) = before { for (n, v) in m.iter_mut().enumerate() { let t = (n + 1) as f32 / HOP as f32; *v = p[n] * (1.0 - t) + *v * t; } }
            mid.write(j * PIECE * HOP, &m)?;
        }
        f.done[k] = true;
    }
}

/// The fast part, from start to end in one go, so the level never jumps. Starts over when only its own settings change.
fn finish(s: &Shared, i: &Item, raw: &Raw, mid: &Pcm, out: &Pcm, key: &Sound, wrong: &Mutex<Option<anyhow::Error>>) -> Result<()> {
    let hops = raw.hops();
    'again: loop {
        while i.touched.lock().elapsed() < Duration::from_millis(200) { thread::sleep(Duration::from_millis(20)); }
        let v = i.version.load(SeqCst); let sound = i.used();
        if slow_part(&sound) != *key { return Ok(()); }
        i.hops.store(0, SeqCst);
        let mut c = Chain::new(true); let mut x: Hop = [0.0; HOP]; let mut ready = 0;
        let stopped = || i.gone.load(Relaxed) || s.quit.load(Relaxed) || s.better(i);
        let get = |h: usize, x: &mut Hop, ready: &mut usize| -> Result<bool> {
            while h < hops && *ready <= h {
                if let Some(e) = wrong.lock().take() { return Err(e); }
                if stopped() || i.version.load(SeqCst) != v { return Ok(false); }
                if let Some(f) = &*i.front.lock() { while *ready < hops && f.done[*ready / PIECE] { *ready += PIECE; } }
                if *ready <= h { thread::sleep(Duration::from_millis(5)); }
            }
            mid.read(h * HOP, x)?; Ok(true)
        };
        // Level and tone settle on the first ten seconds, so the file is right from its first word.
        let (mut warm, mut late, mut buf, mut made) = (hops.min(1000), 0, Vec::with_capacity(HOP * 102), 0usize); let mut h = 0; let mut top = Vec::with_capacity(100);
        while made < hops {
            if !get(h, &mut x, &mut ready)? || (h % 16 == 0 && (stopped() || i.version.load(SeqCst) != v)) { if stopped() || i.gone.load(Relaxed) { return Ok(()); } continue 'again; }
            if warm == 0 && h % 100 == 0 { let mut v = i.settled.lock(); if h / 100 < v.len() { v[h / 100] = c.settled(); } else { v.push(c.settled()); } }
            c.back(&mut x, &sound); h += 1;
            if warm > 0 { warm -= 1; if warm == 0 { h = 0; for _ in 0..BREAK { x.fill(0.0); c.back(&mut x, &sound); } late = c.back_delay(); } continue; }
            buf.extend(x.iter().map(|v| if v.is_finite() { *v } else { 0.0 }));
            while late > 0 && !buf.is_empty() { let n = late.min(buf.len()); buf.drain(..n); late -= n; }
            let full = buf.len() / HOP;
            if full >= 100 || made + full >= hops {
                let n = full.min(hops - made); out.write(made * HOP, &buf[..n * HOP])?;
                top.clear(); top.extend(buf[..n * HOP].chunks(HOP).map(peak)); i.peaks.lock()[made..made + n].copy_from_slice(&top);
                buf.drain(..n * HOP); made += n; i.hops.store(made, SeqCst);
            }
        }
        i.finished.store(v, SeqCst); return Ok(());
    }
}

/// Plays the chosen file from the playhead through the live path.
fn play(s: &Shared) {
    crate::audio_thread();
    while !s.quit.load(Relaxed) {
        let item = s.current().filter(|i| i.ready());
        let (true, Some(i)) = (s.play.load(SeqCst), item) else { thread::sleep(Duration::from_millis(15)); continue };
        let (Some(raw), Some(id)) = (i.raw.get(), s.ears.device()) else { s.play.store(false, SeqCst); continue };
        let (mut tx, rx) = RingBuffer::<f32>::new(24_000); let size = tx.slots(); let player = Player::start(id.clone(), rx, s.ears.reserve());
        let mut c = Chain::new(true);
        let (mut seek, mut h, mut check, mut fade) = (s.seeks.load(SeqCst).wrapping_sub(1), 0usize, Instant::now(), 0f32); let mut x: Hop = [0.0; HOP];
        loop {
            if s.quit.load(Relaxed) || i.gone.load(Relaxed) || *s.chosen.lock() != i.id { break; }
            let on = s.play.load(SeqCst); if !on && fade == 0.0 { break; }
            if check.elapsed() > Duration::from_secs(1) { check = Instant::now(); if s.ears.device().as_ref() != Some(&id) { break; } }
            let sound = i.used(); let now = s.seeks.load(SeqCst);
            let read = |h: usize, x: &mut Hop| if raw.pcm.read(h * HOP, x).is_err() { x.fill(0.0); };
            if now != seek {
                let at = s.at.load(SeqCst) as usize; seek = now; h = if at + HOP >= raw.len { 0 } else { at / HOP };
                // Let the models settle on what comes just before, so there is no burst of noise.
                let from = h.saturating_sub(100); { let v = i.settled.lock(); if let Some(v) = v.get(from / 100).or(v.last()) { c.settle(v); } }
                for k in from..h { read(k, &mut x); c.run(&mut x, &[0.0; HOP], &sound, true, false); } fade = 0.0;
            }
            if size - tx.slots() > s.ears.reserve().load(Relaxed) as usize + HOP * 3 { thread::sleep(Duration::from_millis(3)); continue; }
            read(h, &mut x); h += 1; c.run(&mut x, &[0.0; HOP], &sound, true, false);
            let (g, to) = (lin(s.ears.gain()), on as u8 as f32); let from = fade; fade = to;
            for (n, v) in if s.original.load(Relaxed) { &c.original } else { &x }.iter().enumerate() { let _ = tx.push(v * g * (from + (to - from) * (n + 1) as f32 / HOP as f32)); }
            if let Some(mut r) = s.read.try_lock() { r.clone_from(&c.read); }
            let heard = (h * HOP).saturating_sub(c.delay() + size - tx.slots());
            // A click on the waveform in the meantime wins.
            if s.seeks.load(SeqCst) == seek && on { s.at.store(heard.min(raw.len) as u64, SeqCst); }
            if heard >= raw.len { s.play.store(false, SeqCst); s.at.store(0, SeqCst); break; }
        }
        thread::sleep(Duration::from_millis(40)); player.stop();
    }
}
