//! A USB camera that exists only in software, built the same way as the Hush microphone.
//!
//! This is a USB/IP server for one USB Video Class device. The signed usbip-win2 bus driver plugs it into
//! Windows and Windows' own camera driver does the rest, so every app sees a normal webcam. Hush uses it
//! twice: as the camera other apps pick, and in tests to stand in for real webcams with real faults.
//! It listens on this computer only.
use parking_lot::Mutex;
use std::{collections::VecDeque, io::{self, Read, Write}, net::{Ipv4Addr, TcpListener, TcpStream}, sync::{Arc, Condvar, atomic::{AtomicBool, AtomicU64, Ordering::*}}, thread, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pixel { Nv12, Yuy2, Mjpg }
/// One picture size. Intervals are in units of 100 ns, the way USB counts them.
#[derive(Clone, Debug)]
pub struct Size { pub w: u16, pub h: u16, pub intervals: Vec<u32> }
impl Size { pub fn new(w: u16, h: u16, fps: &[u32]) -> Self { Self { w, h, intervals: fps.iter().map(|f| 10_000_000 / f).collect() } } }
#[derive(Clone, Debug)]
pub struct Format { pub pixel: Pixel, pub sizes: Vec<Size> }

/// A knob on the camera. `unit` 1 is the lens and sensor, 2 is the picture processing.
#[derive(Clone, Debug)]
pub struct Knob { pub unit: u8, pub selector: u8, pub bit: u8, pub len: u8, pub min: i32, pub max: i32, pub step: i32, pub def: i32, pub cur: i32 }

#[derive(Clone, Debug)]
pub struct Model { pub name: String, pub maker: String, pub serial: String, pub vendor: u16, pub product: u16, pub bus_id: &'static str, pub formats: Vec<Format>, pub knobs: Vec<Knob>,
    /// Whether the device takes frame rates it does not list, the way some real cameras do.
    pub lenient: bool }

/// What the app on the other side asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask { pub pixel: Pixel, pub w: u32, pub h: u32, pub interval: u32 }
impl Ask { pub fn bytes(&self) -> usize { frame_bytes(self.pixel, self.w, self.h) } }
fn frame_bytes(p: Pixel, w: u32, h: u32) -> usize { let n = (w * h) as usize; match p { Pixel::Nv12 => n * 3 / 2, Pixel::Yuy2 => n * 2, Pixel::Mjpg => n / 2 } }

/// Where the pictures come from. `next` waits until a picture is due and puts it in `out`.
/// Returning false means there is nothing to send yet.
pub trait Feed: Send + 'static { fn next(&mut self, ask: Ask, knobs: &[Knob], out: &mut Vec<u8>) -> bool; }

struct Shared { model: Model, knobs: Mutex<Vec<Knob>>, ask: Mutex<Ask>, streaming: Arc<AtomicBool>, attached: Arc<AtomicBool>, sent: Arc<AtomicU64> }
#[derive(Default)]
struct Queue { urbs: VecDeque<(u32, u32)>, live: bool, closed: bool }
type Line = (std::sync::Mutex<Queue>, Condvar);

pub struct UsbCam { pub port: u16, pub attached: Arc<AtomicBool>, pub streaming: Arc<AtomicBool>, pub sent: Arc<AtomicU64>, shared: Arc<Shared>, stop: Arc<AtomicBool>, live: Arc<Mutex<Option<TcpStream>>> }
impl UsbCam {
    pub fn start(model: Model, feed: impl Feed, port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port(); listener.set_nonblocking(true)?;
        let first = ask(&model, 1, 1, 0);
        let shared = Arc::new(Shared { knobs: Mutex::new(model.knobs.clone()), ask: Mutex::new(first), streaming: Default::default(), attached: Default::default(), sent: Default::default(), model });
        let me = Self { port, attached: shared.attached.clone(), streaming: shared.streaming.clone(), sent: shared.sent.clone(), shared, stop: Default::default(), live: Default::default() };
        let (shared, stop, live) = (me.shared.clone(), me.stop.clone(), me.live.clone());
        let feed: Arc<Mutex<dyn Feed>> = Arc::new(Mutex::new(feed));
        thread::Builder::new().name("hush-usbcam".into()).spawn(move || while !stop.load(Relaxed) {
            match listener.accept() {
                Ok((s, _)) => {
                    let _ = s.set_nonblocking(false); let _ = s.set_nodelay(true); let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                    let (shared, live, feed) = (shared.clone(), live.clone(), feed.clone());
                    // Listing requests come on their own connection, so each one gets a thread.
                    thread::spawn(move || { crate::hurry(); if let Err(e) = serve(s, &shared, &feed, &live) { log::info!("usb camera connection ended: {e}"); } });
                }
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        })?;
        Ok(me)
    }
    pub fn asked(&self) -> Ask { *self.shared.ask.lock() }
    pub fn knobs(&self) -> Vec<Knob> { self.shared.knobs.lock().clone() }
}
impl Drop for UsbCam { fn drop(&mut self) { self.stop.store(true, Relaxed); if let Some(s) = self.live.lock().take() { let _ = s.shutdown(std::net::Shutdown::Both); } } }

fn ask(m: &Model, format: u8, frame: u8, interval: u32) -> Ask {
    let f = m.formats.get((format as usize).wrapping_sub(1)).unwrap_or(&m.formats[0]);
    let s = f.sizes.get((frame as usize).wrapping_sub(1)).unwrap_or(&f.sizes[0]);
    let listed = *s.intervals.iter().min_by_key(|i| i.abs_diff(interval)).unwrap();
    let interval = if interval == 0 { s.intervals[0] } else if m.lenient { interval.max(40_000) } else { listed };
    Ask { pixel: f.pixel, w: s.w as u32, h: s.h as u32, interval }
}

fn device(m: &Model) -> Vec<u8> { let (v, p) = (m.vendor.to_le_bytes(), m.product.to_le_bytes()); vec![18, 1, 0x00, 0x02, 0xEF, 2, 1, 64, v[0], v[1], p[0], p[1], 0x00, 0x01, 1, 2, 3, 1] }

pub(crate) fn configuration(m: &Model) -> Vec<u8> {
    let bits = |unit| m.knobs.iter().filter(|k| k.unit == unit).fold(0u32, |a, k| a | 1 << k.bit).to_le_bytes();
    let (lens, pic) = (bits(1), bits(2));
    let units: Vec<u8> = [
        &[18u8, 0x24, 2, 1, 0x01, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 3, lens[0], lens[1], lens[2]][..],
        &[12, 0x24, 5, 2, 1, 0, 0, 2, pic[0], pic[1], 0, 0],
        &[9, 0x24, 3, 3, 0x01, 0x01, 0, 2, 0],
    ].concat();
    let n = (13 + units.len()) as u16;
    let mut control = vec![9u8, 4, 0, 0, 0, 0x0E, 1, 0, 2];
    control.extend([13, 0x24, 1, 0x10, 0x01, n as u8, (n >> 8) as u8, 0x00, 0x6C, 0xDC, 0x02, 1, 1]); control.extend(units);

    let mut formats = vec![];
    for (i, f) in m.formats.iter().enumerate() {
        let (i, count) = (i as u8 + 1, f.sizes.len() as u8);
        let kind = if f.pixel == Pixel::Mjpg { formats.extend([11u8, 0x24, 6, i, count, 1, 1, 0, 0, 0, 0]); 7 } else {
            let (cc, bpp) = if f.pixel == Pixel::Nv12 { (b"NV12", 12) } else { (b"YUY2", 16) };
            formats.extend([27u8, 0x24, 4, i, count]); formats.extend(cc); formats.extend([0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]); formats.extend([bpp, 1, 0, 0, 0, 0]); 5 };
        for (j, s) in f.sizes.iter().enumerate() {
            let bytes = frame_bytes(f.pixel, s.w as u32, s.h as u32) as u32;
            let rate = |i: u32| ((bytes as u64 * 8 * 10_000_000 / i as u64).min(u32::MAX as u64)) as u32;
            let (fast, slow) = (*s.intervals.iter().min().unwrap(), *s.intervals.iter().max().unwrap());
            formats.extend([26 + 4 * s.intervals.len() as u8, 0x24, kind, j as u8 + 1, 0]); formats.extend(s.w.to_le_bytes()); formats.extend(s.h.to_le_bytes());
            for v in [rate(slow), rate(fast), bytes, s.intervals[0]] { formats.extend(v.to_le_bytes()); }
            formats.push(s.intervals.len() as u8); for v in &s.intervals { formats.extend(v.to_le_bytes()); }
        }
        // Colors as every HD camera names them: BT.709.
        formats.extend([6, 0x24, 13, 1, 1, 1]);
    }
    let head = 13 + m.formats.len(); let n = (head + formats.len()) as u16;
    let mut stream = vec![9u8, 4, 1, 0, 1, 0x0E, 2, 0, 0, head as u8, 0x24, 1, m.formats.len() as u8, n as u8, (n >> 8) as u8, 0x81, 0, 3, 0, 0, 0, 1];
    stream.extend(vec![0; m.formats.len()]); stream.extend(formats); stream.extend([7, 5, 0x81, 2, 0, 2, 0]);

    let body = [&[8u8, 11, 0, 2, 0x0E, 3, 0, 2][..], &control, &stream].concat();
    let n = (body.len() + 9) as u16;
    [&[9u8, 2, n as u8, (n >> 8) as u8, 2, 1, 0, 0x80, 250][..], &body].concat()
}

fn string(m: &Model, i: u8) -> Option<Vec<u8>> {
    let s = match i { 0 => return Some(vec![4, 3, 0x09, 0x04]), 1 => &m.maker, 2 => &m.name, 3 => &m.serial, _ => return None };
    let mut d = vec![0, 3]; for c in s.encode_utf16().take(126) { d.extend(c.to_le_bytes()); } d[0] = d.len() as u8; Some(d)
}

/// The probe and commit block, where camera and app agree on size and speed.
fn deal(m: &Model, d: &[u8]) -> (Vec<u8>, Ask) {
    let at = |i: usize| d.get(i).copied().unwrap_or(0);
    let (f, s) = (at(2).clamp(1, m.formats.len() as u8), at(3).max(1)); let s = s.min(m.formats[f as usize - 1].sizes.len() as u8);
    let a = ask(m, f, s, u32::from_le_bytes([at(4), at(5), at(6), at(7)]));
    let mut p = vec![0u8; 34]; p[0] = 1; p[2] = f; p[3] = s; p[4..8].copy_from_slice(&a.interval.to_le_bytes());
    p[16..18].copy_from_slice(&16u16.to_le_bytes()); p[18..22].copy_from_slice(&(a.bytes() as u32).to_le_bytes()); p[22..26].copy_from_slice(&(a.bytes() as u32 + HEAD as u32).min(PIECE).to_le_bytes());
    p[26..30].copy_from_slice(&48_000_000u32.to_le_bytes()); p[30] = 3; p[31] = 1; p[32] = 1; p[33] = 1;
    (p, a)
}

fn be32(b: &[u8], at: usize) -> u32 { u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) }
fn words(w: [u32; 12]) -> Vec<u8> { w.iter().flat_map(|v| v.to_be_bytes()).collect() }
fn reply(seq: u32, status: i32, len: u32) -> Vec<u8> { words([3, seq, 0, 0, 0, status as u32, len, 0, u32::MAX, 0, 0, 0]) }
fn describe(m: &Model) -> Vec<u8> {
    let mut d = vec![0u8; 0x138]; d[..17].copy_from_slice(b"/sys/devices/hush"); d[256..256 + m.bus_id.len()].copy_from_slice(m.bus_id.as_bytes());
    d[291] = 1; d[295] = 2; d[299] = 3; // bus 1, device 2, high speed
    d[300..302].copy_from_slice(&m.vendor.to_be_bytes()); d[302..304].copy_from_slice(&m.product.to_be_bytes());
    d[304] = 1; d[306] = 0xEF; d[307] = 2; d[308] = 1; d[309] = 0; d[310] = 1; d[311] = 2; d
}
const HEAD: usize = 12;
/// Windows refuses larger transfers from a high speed device. Smaller pictures still go in one.
const PIECE: u32 = 3 << 20;

fn serve(mut s: TcpStream, sh: &Shared, feed: &Mutex<dyn Feed>, live: &Mutex<Option<TcpStream>>) -> io::Result<()> {
    let mut h = [0u8; 8]; s.read_exact(&mut h)?;
    let id = sh.model.bus_id;
    match u16::from_be_bytes([h[2], h[3]]) {
        0x8005 => { let mut r = vec![0x01, 0x11, 0x00, 0x05, 0, 0, 0, 0, 0, 0, 0, 1]; r.extend(describe(&sh.model)); r.extend([0x0E, 1, 0, 0, 0x0E, 2, 0, 0]); return s.write_all(&r); }
        0x8003 => {
            let mut want = [0u8; 32]; s.read_exact(&mut want)?;
            let ok = want.starts_with(id.as_bytes()) && want[id.len()] == 0 && !sh.attached.swap(true, SeqCst);
            let mut r = vec![0x01, 0x11, 0x00, 0x03, 0, 0, 0, !ok as u8]; if !ok { return s.write_all(&r); }
            r.extend(describe(&sh.model)); if let Err(e) = s.write_all(&r) { sh.attached.store(false, SeqCst); return Err(e); }
        }
        _ => return Err(io::Error::other("not a usbip request")),
    }
    let _ = s.set_read_timeout(None); *live.lock() = s.try_clone().ok();
    let line: Line = Default::default();
    let r = s.try_clone().map(Mutex::new).and_then(|out| thread::scope(|sc| {
        sc.spawn(|| { crate::hurry(); pump(sh, &line, &out, feed) });
        let r = control(&mut s, sh, &line, &out);
        line.0.lock().unwrap().closed = true; line.1.notify_all(); r
    }));
    sh.streaming.store(false, SeqCst); sh.attached.store(false, SeqCst); *live.lock() = None; r
}

/// Answers everything except pictures: descriptors, the size and speed deal, and the knobs.
fn control(s: &mut TcpStream, sh: &Shared, line: &Line, out: &Mutex<TcpStream>) -> io::Result<()> {
    let m = &sh.model; let mut config = 0u8; let mut probe = deal(m, &[]).0; let mut h = [0u8; 48];
    let live = |on: bool| { sh.streaming.store(on, SeqCst); line.0.lock().unwrap().live = on; line.1.notify_all(); };
    loop {
        s.read_exact(&mut h)?;
        let (cmd, seq, dir, ep) = (be32(&h, 0), be32(&h, 4), be32(&h, 12), be32(&h, 16));
        match cmd {
            1 => {
                let len = be32(&h, 24); if len > 1 << 27 { return Err(io::Error::other("oversized transfer")); }
                let mut data = vec![0u8; if dir == 0 { len as usize } else { 0 }]; s.read_exact(&mut data)?;
                if ep == 1 && dir == 1 { line.0.lock().unwrap().urbs.push_back((seq, len)); line.1.notify_all(); continue; }
                let q: [u8; 8] = h[40..48].try_into().unwrap();
                let value = u16::from_le_bytes([q[2], q[3]]); let want = u16::from_le_bytes([q[6], q[7]]) as usize; let sel = q[3];
                let answer: Option<Vec<u8>> = match (q[0], q[1]) {
                    (0x80, 6) => match value >> 8 { 1 => Some(device(m)), 2 => Some(configuration(m)), 3 => string(m, value as u8), 6 => Some(vec![10, 6, 0, 2, 0xEF, 2, 1, 64, 1, 0]), _ => None },
                    (0x80..=0x82, 0) => Some(vec![0, 0]), (0x80, 8) => Some(vec![config]), (0x81, 10) => Some(vec![0]),
                    (0x00, 9) => { config = value as u8; Some(vec![]) } (0x01, 11) => Some(vec![]),
                    // Clearing the pipe is how Windows stops a camera that streams this way.
                    (0x02, 1) => { live(false); Some(vec![]) } (0x00..=0x02, 1 | 3 | 5) => Some(vec![]),
                    (0x21, 1) if q[4] == 1 => { let (p, a) = deal(m, &data); probe = p; if sel == 2 { *sh.ask.lock() = a; live(true); } Some(vec![]) }
                    (0xA1, r) if q[4] == 1 => Some(match r { 0x85 => vec![34, 0], 0x86 => vec![3], _ => probe.clone() }),
                    (0x21, 1) => { let mut k = sh.knobs.lock(); k.iter_mut().find(|k| k.unit == q[5] && k.selector == sel).map(|k| { let mut v = [0u8; 4]; let n = data.len().min(4); v[..n].copy_from_slice(&data[..n]); let v = i32::from_le_bytes(v); k.cur = if k.len == 2 { v as i16 as i32 } else { v }.clamp(k.min, k.max); vec![] }) }
                    (0xA1, r) => { let k = sh.knobs.lock(); k.iter().find(|k| k.unit == q[5] && k.selector == sel).map(|k| match r { 0x85 => vec![k.len, 0], 0x86 => vec![3], _ => match r { 0x82 => k.min, 0x83 => k.max, 0x84 => k.step, 0x87 => k.def, _ => k.cur }.to_le_bytes()[..k.len as usize].to_vec() }) }
                    _ => None,
                };
                let r = match answer { Some(mut a) => { a.truncate(want); let n = if dir == 0 { data.len() } else { a.len() }; let mut r = reply(seq, 0, n as u32); if dir == 1 { r.extend(a); } r } None => reply(seq, -32, 0) };
                out.lock().write_all(&r)?;
            }
            2 => {
                let victim = be32(&h, 20); let mut q = line.0.lock().unwrap(); let before = q.urbs.len(); q.urbs.retain(|u| u.0 != victim);
                let status = if q.urbs.len() < before { -104i32 } else { 0 };
                out.lock().write_all(&words([4, seq, 0, 0, 0, status as u32, 0, 0, 0, 0, 0, 0]))?;
            }
            _ => return Err(io::Error::other("unknown usbip command")),
        }
    }
}

/// Sends each picture as one or more transfers, every one starting with the small header USB video uses.
fn pump(sh: &Shared, line: &Line, out: &Mutex<TcpStream>, feed: &Mutex<dyn Feed>) {
    let mut feed = feed.lock(); let mut toggle = 0u8; let mut pic = vec![]; let began = std::time::Instant::now();
    loop {
        { let mut q = line.0.lock().unwrap(); while !q.closed && !(q.live && !q.urbs.is_empty()) { q = line.1.wait(q).unwrap(); } if q.closed { return; } }
        let ask = *sh.ask.lock(); let knobs = sh.knobs.lock().clone();
        if !feed.next(ask, &knobs, &mut pic) || pic.is_empty() { continue; }
        let (mut at, clock) = (0, (began.elapsed().as_micros() as u64 * 48) as u32); toggle ^= 1;
        while at < pic.len() {
            let mut q = line.0.lock().unwrap();
            while !q.closed && q.live && q.urbs.is_empty() { q = line.1.wait(q).unwrap(); }
            if q.closed { return; } if !q.live { break; }
            let (seq, room) = q.urbs.pop_front().unwrap();
            let n = (room as usize).saturating_sub(HEAD).min(pic.len() - at); if n == 0 { continue; }
            let end = at + n == pic.len();
            let mut r = reply(seq, 0, (n + HEAD) as u32); r.reserve(n + HEAD);
            r.extend([HEAD as u8, 0x8C | toggle | (end as u8) << 1]); r.extend(clock.to_le_bytes()); r.extend(clock.to_le_bytes()); r.extend([0, 0]);
            r.extend(&pic[at..at + n]); at += n;
            let mut o = out.lock(); drop(q); if o.write_all(&r).is_err() { return; }
        }
        sh.sent.fetch_add(1, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_gets_4k_in_pieces_it_accepts() {
        let m = Model { name: "x".into(), maker: "x".into(), serial: "x".into(), vendor: 1, product: 1, bus_id: "1-1", lenient: false, knobs: vec![], formats: vec![Format { pixel: Pixel::Nv12, sizes: vec![Size::new(1920, 1080, &[60, 30]), Size::new(3840, 2160, &[30])] }] };
        for (s, w, whole) in [(1u8, 1920u32, true), (2, 3840, false)] { let mut d = vec![0u8; 34]; d[2] = 1; d[3] = s; let (p, a) = deal(&m, &d); assert_eq!(a.w, w); let n = |i: usize| u32::from_le_bytes([p[i], p[i + 1], p[i + 2], p[i + 3]]); assert_eq!(n(18), a.bytes() as u32); assert!(n(22) < 4 << 20); assert_eq!(n(22) as usize >= a.bytes() + HEAD, whole); }
    }
}
