//! Lets other programs on this PC see the picture, draw on it and change it. `sdk/PROTOCOL.md` describes the line, `sdk/python` speaks it.
//! Commands are lines of JSON on a named pipe. Pictures sit in memory both sides can see, so nothing is packed or copied twice.
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::{fs::File, io::{BufRead, BufReader, Read, Write}, os::windows::io::FromRawHandle, sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, AtomicU64, Ordering::*}}, thread, time::{Duration, Instant}};
use windows::{Win32::{Foundation::*, Storage::FileSystem::*, System::{Memory::*, Pipes::*}}, core::HSTRING};

pub const PROTOCOL: u64 = 1;
/// Commands this file does not know go to the app: the microphone, sounds, the look and so on.
pub type Ask = Arc<dyn Fn(&str, &Value) -> Result<Value> + Send + Sync>;
/// What the camera side has to offer the line.
pub trait Host: Send + Sync + 'static { fn tools(&self) -> &Tools; fn wake(&self); /// Why there is no picture right now.
    fn why(&self) -> String; fn cover(&self); }

/// Memory shared with one other program. Goes away when both sides let go of it.
struct Memory { handle: HANDLE, at: MEMORY_MAPPED_VIEW_ADDRESS, len: usize, name: String }
unsafe impl Send for Memory {} unsafe impl Sync for Memory {}
impl Memory {
    fn new(len: usize) -> Result<Self> {
        use std::hash::{BuildHasher, Hasher}; let r = || std::collections::hash_map::RandomState::new().build_hasher().finish(); let name = format!("Local\\hush-{:016x}{:016x}", r(), r());
        unsafe { let handle = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, (len as u64 >> 32) as u32, len as u32, &HSTRING::from(&name))?; let at = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len); if at.Value.is_null() { let e = windows::core::Error::from_thread(); let _ = CloseHandle(handle); return Err(e.into()); } Ok(Self { handle, at, len, name }) }
    }
    fn part(&self, from: usize, len: usize) -> &[u8] { assert!(from + len <= self.len); unsafe { std::slice::from_raw_parts((self.at.Value as *const u8).add(from), len) } }
    #[allow(clippy::mut_from_ref)] // The slot rules in `Feed` make sure that only one side touches a part at a time.
    fn part_mut(&self, from: usize, len: usize) -> &mut [u8] { assert!(from + len <= self.len); unsafe { std::slice::from_raw_parts_mut((self.at.Value as *mut u8).add(from), len) } }
}
impl Drop for Memory { fn drop(&mut self) { unsafe { let _ = UnmapViewOfFile(self.at); let _ = CloseHandle(self.handle); } } }

/// To RGBA with the color already multiplied by its opacity, which is what blending wants.
fn rgba(from: &[u8], per: usize, bgr: bool) -> Vec<u8> {
    let (r, b) = if bgr { (2, 0) } else { (0, 2) }; let mut v = vec![255u8; from.len() / per * 4];
    if per == 3 { for (o, i) in v.chunks_exact_mut(4).zip(from.chunks_exact(3)) { (o[0], o[1], o[2]) = (i[r], i[1], i[b]); } }
    else { for (o, i) in v.chunks_exact_mut(4).zip(from.chunks_exact(4)) { let a = i[3] as u32; let m = |c: u8| ((c as u32 * a + 127) / 255) as u8; (o[0], o[1], o[2], o[3]) = (m(i[r]), m(i[1]), m(i[b]), i[3]); } }
    v
}

/// The live picture for one program. Three places in memory: one it reads, the newest finished one, and one being written.
pub struct Feed { pub w: u32, pub h: u32, pub bgr: bool, pub raw: bool, /// This program hands every picture back changed.
    pub filter: bool, /// Nothing may be shown that this program has not worked on.
    pub private: bool, memory: Memory, s: Mutex<Slots>, bell: Condvar }
struct Slots { held: Option<(usize, u64)>, fresh: Option<(usize, u64)>, back: Option<(Arc<Vec<u8>>, u64, Instant)>, seen: Option<Instant> }
impl Feed {
    fn new(w: u32, h: u32, bgr: bool, raw: bool, filter: bool, private: bool) -> Result<Self> { Ok(Self { w, h, bgr, raw, filter, private, memory: Memory::new((w * h * 3) as usize * 3)?, s: Mutex::new(Slots { held: None, fresh: None, back: None, seen: None }), bell: Condvar::new() }) }
    fn bytes(&self) -> usize { (self.w * self.h * 3) as usize }
    /// A program that stops asking, for example because it hangs, must not keep the camera on.
    pub fn alive(&self) -> bool { self.s.lock().unwrap().seen.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) }
    pub fn put(&self, n: u64, draw: impl FnOnce(&mut [u8]) -> Result<()>) -> Result<()> {
        let free = { let s = self.s.lock().unwrap(); (0..3).find(|i| s.held.is_none_or(|h| h.0 != *i) && s.fresh.is_none_or(|f| f.0 != *i)).unwrap() };
        draw(self.memory.part_mut(free * self.bytes(), self.bytes()))?; self.s.lock().unwrap().fresh = Some((free, n)); self.bell.notify_all(); Ok(())
    }
    /// Takes back the picture the program holds, and waits for the next one.
    fn next(&self, give: bool, wait: Duration) -> Option<(usize, u64)> {
        let held = { let mut s = self.s.lock().unwrap(); s.seen = Some(Instant::now()); s.held };
        let back = held.filter(|_| give && self.filter).map(|(i, n)| (Arc::new(rgba(self.memory.part(i * self.bytes(), self.bytes()), 3, self.bgr)), n, Instant::now()));
        let mut s = self.s.lock().unwrap(); if back.is_some() { s.back = back; } s.held = None; self.bell.notify_all();
        let mut s = self.bell.wait_timeout_while(s, wait, |s| s.fresh.is_none()).unwrap().0; s.held = s.fresh.take(); s.seen = Some(Instant::now()); s.held
    }
    /// The program's version of picture `n`. When it is not done by `until`, its newest one from the last two seconds.
    pub fn result(&self, n: u64, until: Instant) -> Option<(Arc<Vec<u8>>, u64)> {
        let s = self.s.lock().unwrap(); let s = self.bell.wait_timeout_while(s, until.saturating_duration_since(Instant::now()), |s| s.back.as_ref().is_none_or(|b| b.1 < n)).unwrap().0;
        s.back.as_ref().filter(|b| b.2.elapsed() < Duration::from_secs(2)).map(|b| (b.0.clone(), b.1))
    }
}

/// One picture lying on top of the camera.
pub struct Layer { pub id: u64, name: String, pub w: u32, pub h: u32, per: usize, bgr: bool, memory: Memory, art: Mutex<Art> }
#[derive(Clone, Default)]
pub struct Art { pub pixels: Arc<Vec<u8>>, pub version: u64, /// Left, top, width and height, in parts of the whole picture.
    pub place: [f32; 4], pub opacity: f32, pub shown: bool }
impl Layer { pub fn art(&self) -> Art { self.art.lock().unwrap().clone() } }

struct Link { name: String, feed: Mutex<Option<Arc<Feed>>>, layers: Mutex<Vec<Arc<Layer>>> }
/// For the window: who is connected and what they do.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tool { pub name: String, pub sees: bool, pub changes: bool, pub draws: bool }

#[derive(Default)]
pub struct Tools { on: AtomicBool, links: Mutex<Vec<Arc<Link>>>, count: AtomicU64 }
impl Tools {
    pub fn on(&self) -> bool { self.on.load(Relaxed) }
    fn links(&self) -> Vec<Arc<Link>> { if self.on() { self.links.lock().unwrap().clone() } else { vec![] } }
    /// A private one counts even when its program hangs, so that nothing unprocessed gets out meanwhile.
    pub fn feeds(&self) -> Vec<Arc<Feed>> { self.links().iter().filter_map(|l| l.feed.lock().unwrap().clone()).filter(|f| f.alive() || f.private).collect() }
    /// In the order they were made, so a later one lies on top.
    pub fn layers(&self) -> Vec<Arc<Layer>> { let mut v: Vec<_> = self.links().iter().flat_map(|l| l.layers.lock().unwrap().clone()).filter(|l| l.art.lock().unwrap().shown).collect(); v.sort_by_key(|l| l.id); v }
    pub fn list(&self) -> Vec<Tool> {
        let mut v: Vec<Tool> = vec![];
        for l in self.links() { let f = l.feed.lock().unwrap().clone().filter(|f| f.alive()); let t = Tool { name: l.name.clone(), sees: f.is_some(), changes: f.is_some_and(|f| f.filter), draws: l.layers.lock().unwrap().iter().any(|l| l.art.lock().unwrap().shown) };
            match v.iter_mut().find(|x| x.name == t.name) { Some(x) => { x.sees |= t.sees; x.changes |= t.changes; x.draws |= t.draws; } None => v.push(t) } }
        v
    }
    /// Whether a program is working whose changes nobody may go without.
    pub fn private(&self) -> bool { self.feeds().iter().any(|f| f.private) }
    pub fn set(&self, on: bool) { self.on.store(on, Relaxed); }
}

/// Waits for programs until Hush closes. Web pages and other computers cannot reach a named pipe.
pub fn serve(host: std::sync::Weak<impl Host>, name: String, ask: Ask) {
    let _ = thread::Builder::new().name("hush-tools".into()).spawn(move || { let path = HSTRING::from(&name); let mut first = true;
        while host.strong_count() > 0 {
            let open = PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
            let p = unsafe { CreateNamedPipeW(&path, open, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 32, 65536, 65536, 0, None) };
            if p.is_invalid() { let e = windows::core::Error::from_thread(); if first { log::warn!("tools line: {e}"); return; } thread::sleep(Duration::from_secs(1)); continue; } first = false;
            let ok = unsafe { ConnectNamedPipe(p, None) }; let pipe = unsafe { File::from_raw_handle(p.0 as _) }; if ok.is_err() && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED { continue; }
            let (Some(h), ask) = (host.upgrade(), ask.clone()) else { return }; let _ = thread::Builder::new().name("hush-tool".into()).spawn(move || visit(&*h, pipe, &ask));
        } });
}

fn visit(h: &impl Host, pipe: File, ask: &Ask) {
    let link = Arc::new(Link { name: String::new(), feed: Default::default(), layers: Default::default() }); let mut link = link; let mut known = false;
    let mut lines = BufReader::new(&pipe); let mut line = vec![];
    loop {
        line.clear(); match lines.by_ref().take(1 << 20).read_until(b'\n', &mut line) { Ok(n) if n > 0 && line.ends_with(b"\n") => {} _ => break }
        let r = serde_json::from_slice::<Value>(&line).context("That line is not JSON.").and_then(|q| {
            let what = q["do"].as_str().context("Every line needs a \"do\".")?;
            if !known {
                ensure!(what == "hello", "Say hello first."); let v = q["protocol"].as_u64().unwrap_or(0); ensure!(v == PROTOCOL, "This Hush speaks version {PROTOCOL} of the tools line, and the program speaks {v}. Update the older one.");
                if h.tools().on() { let name: String = q["name"].as_str().unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(40).collect(); link = Arc::new(Link { name: if name.is_empty() { "A program".into() } else { name }, feed: Default::default(), layers: Default::default() }); h.tools().links.lock().unwrap().push(link.clone()); known = true; }
            }
            if !h.tools().on() { return Ok(None); }
            Ok(Some(if what == "hello" { json!({ "hush": ask(what, &q)?, "protocol": PROTOCOL }) } else { answer(h, &link, what, &q)?.map_or_else(|| ask(what, &q), Ok)? }))
        });
        let (r, stop) = match r { Ok(Some(v)) => (json!({ "ok": v }), false), Ok(None) => (json!({ "error": "Hush does not let programs in yet. Open Settings in Hush and switch on Let programs use Hush.", "code": "off" }), true), Err(e) => (json!({ "error": e.to_string() }), false) };
        if (&pipe).write_all(format!("{r}\n").as_bytes()).is_err() || stop { break; }
    }
    // Whoever relied on this program to hide something stays hidden. Covering comes first, so not one picture slips through.
    if h.tools().on() && link.feed.lock().unwrap().as_ref().is_some_and(|f| f.private) { log::info!("{} stopped, camera covered", link.name); h.cover(); }
    h.tools().links.lock().unwrap().retain(|l| !Arc::ptr_eq(l, &link));
}

fn answer(h: &impl Host, link: &Link, what: &str, q: &Value) -> Result<Option<Value>> {
    let yes = |k: &str| q[k].as_bool().unwrap_or(false); let num = |k: &str| q[k].as_f64().map(|v| v as f32); let size = |k: &str, most: u64| -> Result<u32> { let v = q[k].as_u64().with_context(|| format!("\"{k}\" is missing."))?; ensure!((1..=most).contains(&v), "The {k} must be between 1 and {most}."); Ok(v as u32) };
    let bgr = || match q["color"].as_str().unwrap_or("bgr") { "bgr" => Ok(true), "rgb" => Ok(false), c => bail!("Colors come as \"bgr\" or \"rgb\", not \"{c}\".") };
    Ok(Some(match what {
        "feed" => {
            let (w, hi) = (size("width", 1920)?, size("height", 1080)?); ensure!(w >= 64 && hi >= 36 && w % 4 == 0 && hi % 2 == 0, "The width must be a multiple of 4 and at least 64, and the height even and at least 36.");
            let filter = yes("filter");
            if filter && let Some(l) = h.tools().links().iter().find(|l| !std::ptr::eq(&***l, link) && l.feed.lock().unwrap().as_ref().is_some_and(|f| f.filter)) { bail!("{} is already changing the picture. Only one program can do that at a time.", l.name); }
            // Locked only now: two programs asking at once must not each hold their own feed and wait for the other's.
            let mut mine = link.feed.lock().unwrap(); ensure!(mine.is_none(), "This connection already has a feed. Open another connection.");
            let f = Feed::new(w, hi, bgr()?, yes("raw") && !filter, filter, filter && yes("private"))?; let r = json!({ "memory": f.memory.name, "bytes": f.memory.len, "slot": f.bytes() }); *mine = Some(Arc::new(f)); r
        }
        "next" => {
            let f = link.feed.lock().unwrap().clone().context("Ask for a feed first.")?; if !f.alive() { f.s.lock().unwrap().seen = Some(Instant::now()); h.wake(); }
            match f.next(yes("give"), Duration::from_secs_f32(num("wait").unwrap_or(1.0).clamp(0.0, 2.0))) { Some((i, n)) => json!({ "slot": i, "number": n }), None => json!({ "slot": null, "why": h.why() }) }
        }
        "layer" => {
            let name = q["name"].as_str().unwrap_or("").to_string(); let (w, hi) = (size("width", 3840)?, size("height", 2160)?); let per = q["channels"].as_u64().unwrap_or(4) as usize; ensure!(per == 3 || per == 4, "A layer has 3 or 4 channels.");
            let mut all = link.layers.lock().unwrap(); let old = all.iter().position(|l| l.name == name); ensure!(old.is_some() || all.len() < 32, "One program can have 32 layers.");
            // A layer that changes size keeps its place in the pile and stays up until the new picture is ready.
            let (id, art) = old.map(|i| (all[i].id, all[i].art())).unwrap_or_else(|| (h.tools().count.fetch_add(1, Relaxed) + 1, Art { place: [0.0, 0.0, 1.0, 1.0], opacity: 1.0, ..Default::default() }));
            let l = Arc::new(Layer { id, name, w, h: hi, per, bgr: bgr()?, memory: Memory::new((w * hi) as usize * per)?, art: Mutex::new(Art { shown: false, pixels: Default::default(), ..art }) }); let r = json!({ "memory": l.memory.name, "bytes": l.memory.len }); match old { Some(i) => all[i] = l, None => all.push(l) } r
        }
        "paint" => {
            let name = q["name"].as_str().unwrap_or(""); let l = link.layers.lock().unwrap().iter().find(|l| l.name == name).cloned().context("There is no layer with that name.")?;
            let pixels = yes("fresh").then(|| Arc::new(rgba(l.memory.part(0, l.memory.len), l.per, l.bgr))); let mut a = l.art.lock().unwrap(); if let Some(p) = pixels { a.pixels = p; a.version = h.tools().count.fetch_add(1, Relaxed) + 1; }
            for (i, k) in ["x", "y", "width", "height"].into_iter().enumerate() { if let Some(v) = num(k) { ensure!(v.is_finite() && v.abs() <= 16.0 && (i < 2 || v > 0.0), "{k} is a part of the picture: 0.5 is half of it."); a.place[i] = v; } }
            if let Some(v) = num("opacity") { a.opacity = v.clamp(0.0, 1.0); } if let Some(v) = q["shown"].as_bool() { a.shown = v && !a.pixels.is_empty(); } json!({})
        }
        "remove" => { let name = q["name"].as_str().unwrap_or(""); link.layers.lock().unwrap().retain(|l| l.name != name); json!({}) }
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake { tools: Tools, covered: AtomicBool }
    impl Host for Fake { fn tools(&self) -> &Tools { &self.tools } fn wake(&self) {} fn why(&self) -> String { "nothing yet".into() } fn cover(&self) { self.covered.store(true, SeqCst); } }
    struct Client(BufReader<File>);
    impl Client { fn new(name: &str) -> Self { for _ in 0..100 { if let Ok(f) = File::options().read(true).write(true).open(name) { return Self(BufReader::new(f)); } thread::sleep(Duration::from_millis(20)); } panic!("no line") }
        fn say(&mut self, v: Value) -> Value { self.0.get_mut().write_all(format!("{v}\n").as_bytes()).unwrap(); let mut l = String::new(); self.0.read_line(&mut l).unwrap(); serde_json::from_str(&l).unwrap() } }
    fn start(on: bool) -> (Arc<Fake>, String) { let f = Arc::new(Fake { tools: Tools::default(), covered: false.into() }); f.tools.set(on); static N: AtomicU64 = AtomicU64::new(0); let name = format!(r"\\.\pipe\hush-tools-unit-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)); serve(Arc::downgrade(&f), name.clone(), Arc::new(|w, _| if w == "hello" { Ok(json!("1.0")) } else { bail!("no {w}") })); (f, name) }
    fn hello(c: &mut Client) -> Value { c.say(json!({ "do": "hello", "protocol": 1, "name": "Unit" })) }

    #[test]
    fn nothing_gets_in_while_switched_off() {
        let (f, n) = start(false); assert_eq!(hello(&mut Client::new(&n))["code"], "off"); f.tools.set(true); let mut c = Client::new(&n); assert!(c.say(json!({ "do": "feed", "width": 64, "height": 36 }))["error"].is_string(), "no hello, no camera");
        assert_eq!(hello(&mut c)["ok"]["protocol"], 1); assert!(c.say(json!({ "do": "feed", "width": 64, "height": 36 }))["ok"].is_object()); c.say(json!({ "do": "next", "wait": 0 })); assert_eq!(f.tools.feeds().len(), 1);
        f.tools.set(false); assert!(f.tools.feeds().is_empty()); assert_eq!(c.say(json!({ "do": "next" }))["code"], "off");
    }
    #[test]
    fn a_private_tool_that_stops_covers_the_camera() {
        for private in [false, true] { let (f, n) = start(true); let mut c = Client::new(&n); hello(&mut c); c.say(json!({ "do": "feed", "width": 64, "height": 36, "filter": true, "private": private })); let mut d = Client::new(&n); hello(&mut d); assert!(d.say(json!({ "do": "feed", "width": 64, "height": 36, "filter": true }))["error"].as_str().unwrap().contains("already"));
            drop(c); thread::sleep(Duration::from_millis(200)); assert_eq!(f.covered.load(SeqCst), private); assert!(d.say(json!({ "do": "feed", "width": 64, "height": 36, "filter": true }))["ok"].is_object()); }
    }
    #[test]
    fn a_reader_never_sees_its_picture_change() {
        let f = Feed::new(64, 36, true, false, true, false).unwrap(); f.put(1, |b| { b.fill(1); Ok(()) }).unwrap(); let (i, n) = f.next(false, Duration::ZERO).unwrap(); assert_eq!(n, 1);
        for k in 2..9 { f.put(k, |b| { b.fill(k as u8); Ok(()) }).unwrap(); } assert!(f.memory.part(i * f.bytes(), f.bytes()).iter().all(|v| *v == 1)); f.memory.part_mut(i * f.bytes(), f.bytes()).fill(77);
        let (i, n) = f.next(true, Duration::ZERO).unwrap(); assert_eq!((n, f.memory.part(i * f.bytes(), 1)[0]), (8, 8), "the newest one, not a queue"); let (v, n) = f.result(1, Instant::now()).unwrap(); assert_eq!((n, &v[..4]), (1, &[77, 77, 77, 255][..]));
    }
    #[test]
    fn colors_and_opacity() { assert_eq!(rgba(&[1, 2, 3], 3, true), [3, 2, 1, 255]); assert_eq!(rgba(&[200, 100, 0, 128], 4, false), [100, 50, 0, 128]); }
    #[test]
    fn bad_requests_get_an_answer() { let (_f, n) = start(true); let mut c = Client::new(&n); hello(&mut c); for q in [json!({}), json!({ "do": "feed", "width": 63, "height": 36 }), json!({ "do": "feed", "width": 1e12, "height": -4 }), json!({ "do": "layer", "width": 4, "height": 4, "channels": 9 }), json!({ "do": "paint", "name": "x" }), json!({ "do": "next" }), json!({ "do": "dance" })] { assert!(c.say(q.clone())["error"].is_string(), "{q}"); } }
}
