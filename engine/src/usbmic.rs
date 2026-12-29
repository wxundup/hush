//! The Hush microphone: a USB microphone that exists only in software.
//!
//! This is a USB/IP server for one USB Audio Class 1.0 device. The signed usbip-win2 bus driver plugs it
//! into Windows, and Windows' own USB audio driver does the rest, so every app sees a normal microphone
//! called "Hush". It listens on this computer only.
use crate::resample::Follower;
use rtrb::Consumer;
use std::{collections::VecDeque, io::{self, Read, Write}, net::{Ipv4Addr, TcpListener, TcpStream}, sync::{Arc, Condvar, atomic::{AtomicBool, AtomicU32, Ordering::*}}, thread, time::{Duration, Instant}};
use parking_lot::Mutex;

pub const BUS_ID: &str = "1-1";
const RATE: u32 = 48_000;
/// 24-bit mono, 48 samples every millisecond.
const FRAME: usize = 48 * 3;
const MAX_PACKET: u16 = FRAME as u16 + 3;
// pid.codes test id. A public release needs its own registered product id.
const VENDOR: u16 = 0x1209;
const PRODUCT: u16 = 0x0001;

const DEVICE: [u8; 18] = [18, 1, 0x00, 0x02, 0, 0, 0, 64, VENDOR as u8, (VENDOR >> 8) as u8, PRODUCT as u8, (PRODUCT >> 8) as u8, 0x00, 0x01, 1, 2, 3, 1];

fn configuration() -> Vec<u8> {
    let r = RATE.to_le_bytes(); let m = MAX_PACKET.to_le_bytes();
    let body: Vec<u8> = [
        // Audio control: microphone terminal straight to the USB stream.
        &[9u8, 4, 0, 0, 0, 1, 1, 0, 2][..],
        &[9, 0x24, 1, 0x00, 0x01, 30, 0, 1, 1],
        &[12, 0x24, 2, 1, 0x01, 0x02, 0, 1, 0, 0, 0, 0],
        &[9, 0x24, 3, 2, 0x01, 0x01, 0, 1, 0],
        // Streaming: setting 0 is idle, setting 1 carries audio.
        &[9, 4, 1, 0, 0, 1, 2, 0, 0],
        &[9, 4, 1, 1, 1, 1, 2, 0, 0],
        &[7, 0x24, 1, 2, 1, 1, 0],
        &[11, 0x24, 2, 1, 1, 3, 24, 1, r[0], r[1], r[2]],
        &[9, 5, 0x81, 0x05, m[0], m[1], 1, 0, 0],
        &[7, 0x25, 1, 0, 0, 0, 0],
    ].concat();
    let n = (body.len() + 9) as u16;
    [&[9u8, 2, n as u8, (n >> 8) as u8, 2, 1, 0, 0x80, 50][..], &body].concat()
}

fn string(i: u8) -> Option<Vec<u8>> {
    if i == 0 { return Some(vec![4, 3, 0x09, 0x04]); }
    let s = match i { 1 => "Hush", 2 => "Hush", 3 => "HUSH0001", _ => return None };
    let mut d = vec![(2 + s.len() * 2) as u8, 3];
    for c in s.encode_utf16() { d.extend(c.to_le_bytes()); }
    Some(d)
}

struct Urb { seq: u32, packets: Vec<(u32, u32)>, len: u32 }

#[derive(Default)]
struct Queue { urbs: VecDeque<Urb>, closed: bool }

pub struct UsbMic { pub port: u16, pub attached: Arc<AtomicBool>, pub streaming: Arc<AtomicBool>, pub gaps: Arc<AtomicU32>, stop: Arc<AtomicBool>, live: Arc<Mutex<Option<TcpStream>>> }

impl UsbMic {
    /// `source` delivers clean audio; `reserve` is how many samples to hold back against jitter.
    pub fn start(source: Consumer<f32>, reserve: Arc<AtomicU32>, port: u16) -> io::Result<Self> { Self::start_on(Ipv4Addr::LOCALHOST, source, reserve, port) }
    #[doc(hidden)]
    pub fn start_on(ip: Ipv4Addr, source: Consumer<f32>, reserve: Arc<AtomicU32>, port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind((ip, port))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let me = Self { port, attached: Default::default(), streaming: Default::default(), gaps: Default::default(), stop: Default::default(), live: Default::default() };
        let (attached, streaming, gaps, stop, live) = (me.attached.clone(), me.streaming.clone(), me.gaps.clone(), me.stop.clone(), me.live.clone());
        let source = Arc::new(Mutex::new(source));
        thread::Builder::new().name("hush-usb".into()).spawn(move || {
            while !stop.load(Relaxed) {
                match listener.accept() {
                    Ok((s, _)) => {
                        let _ = s.set_nonblocking(false); let _ = s.set_nodelay(true);
                        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                        let (attached, streaming, gaps, reserve, live, source) = (attached.clone(), streaming.clone(), gaps.clone(), reserve.clone(), live.clone(), source.clone());
                        // Listing requests come on their own connection, so each one gets a thread.
                        thread::spawn(move || { if let Err(e) = serve(s, &source, &reserve, &attached, &streaming, &gaps, &live) { log::info!("usb connection ended: {e}"); } });
                    }
                    Err(_) => thread::sleep(Duration::from_millis(50)),
                }
            }
        })?;
        Ok(me)
    }
}
impl Drop for UsbMic {
    fn drop(&mut self) { self.stop.store(true, Relaxed); if let Some(s) = self.live.lock().take() { let _ = s.shutdown(std::net::Shutdown::Both); } }
}

fn be32(b: &[u8], at: usize) -> u32 { u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) }

fn describe() -> Vec<u8> {
    let mut d = vec![0u8; 0x138];
    d[..17].copy_from_slice(b"/sys/devices/hush");
    d[256..256 + BUS_ID.len()].copy_from_slice(BUS_ID.as_bytes());
    d[291] = 1; d[295] = 1; d[299] = 2; // bus 1, device 1, full speed
    d[300..302].copy_from_slice(&VENDOR.to_be_bytes()); d[302..304].copy_from_slice(&PRODUCT.to_be_bytes());
    d[304] = 1; d[309] = 0; d[310] = 1; d[311] = 2;
    d
}

fn serve(mut s: TcpStream, source: &Mutex<Consumer<f32>>, reserve: &AtomicU32, attached: &AtomicBool, streaming: &AtomicBool, gaps: &AtomicU32, live: &Mutex<Option<TcpStream>>) -> io::Result<()> {
    let mut h = [0u8; 8];
    s.read_exact(&mut h)?;
    match u16::from_be_bytes([h[2], h[3]]) {
        0x8005 => {
            let mut r = vec![0x01, 0x11, 0x00, 0x05, 0, 0, 0, 0, 0, 0, 0, 1]; r.extend(describe());
            r.extend([1, 1, 0, 0, 1, 2, 0, 0]);
            return s.write_all(&r);
        }
        0x8003 => {
            let mut id = [0u8; 32]; s.read_exact(&mut id)?;
            let ok = id.starts_with(BUS_ID.as_bytes()) && id[BUS_ID.len()] == 0 && !attached.swap(true, SeqCst);
            let mut r = vec![0x01, 0x11, 0x00, 0x03, 0, 0, 0, !ok as u8];
            if !ok { return s.write_all(&r); }
            r.extend(describe());
            if let Err(e) = s.write_all(&r) { attached.store(false, SeqCst); return Err(e); }
        }
        _ => return Err(io::Error::other("not a usbip request")),
    }
    let _ = s.set_read_timeout(None);
    *live.lock() = s.try_clone().ok();
    let queue = Arc::new((std::sync::Mutex::new(Queue::default()), Condvar::new()));
    let out = Arc::new(Mutex::new(match s.try_clone() { Ok(c) => c, Err(e) => { attached.store(false, SeqCst); return Err(e); } }));
    let r = thread::scope(|sc| {
        let (q, o) = (queue.clone(), out.clone());
        sc.spawn(move || pump(&q, &o, source, reserve, gaps));
        let r = control(&mut s, &queue, &out, streaming);
        queue.0.lock().unwrap().closed = true; queue.1.notify_all();
        r
    });
    streaming.store(false, SeqCst); attached.store(false, SeqCst); *live.lock() = None;
    r
}

fn reply(seq: u32, status: i32, len: u32, packets: u32, errors: u32) -> Vec<u8> {
    let mut r = Vec::with_capacity(48);
    for v in [3, seq, 0, 0, 0, status as u32, len, 0, packets, errors, 0, 0] { r.extend(v.to_be_bytes()); }
    r
}

/// Answers everything except audio data: descriptors, settings, cancellations.
fn control(s: &mut TcpStream, queue: &(std::sync::Mutex<Queue>, Condvar), out: &Mutex<TcpStream>, streaming: &AtomicBool) -> io::Result<()> {
    let (mut config, mut alt) = (0u8, 0u8);
    let mut h = [0u8; 48];
    loop {
        s.read_exact(&mut h)?;
        let (cmd, seq, dir, ep) = (be32(&h, 0), be32(&h, 4), be32(&h, 12), be32(&h, 16));
        match cmd {
            1 => {
                let (len, packets) = (be32(&h, 24), be32(&h, 32));
                if len > 1 << 20 { return Err(io::Error::other("oversized transfer")); }
                let mut data = vec![0u8; if dir == 0 { len as usize } else { 0 }];
                s.read_exact(&mut data)?;
                let iso = if packets != u32::MAX && packets > 0 && ep != 0 { packets.min(1024) } else { 0 };
                let mut desc = vec![0u8; iso as usize * 16]; s.read_exact(&mut desc)?;
                if ep == 1 && dir == 1 {
                    let packets = desc.chunks(16).map(|d| (be32(d, 0), be32(d, 4))).collect();
                    queue.0.lock().unwrap().urbs.push_back(Urb { seq, packets, len });
                    queue.1.notify_all();
                    continue;
                }
                let setup: [u8; 8] = h[40..48].try_into().unwrap();
                let value = u16::from_le_bytes([setup[2], setup[3]]);
                let want = u16::from_le_bytes([setup[6], setup[7]]) as usize;
                let answer: Option<Vec<u8>> = match (setup[0], setup[1]) {
                    (0x80, 6) => match value >> 8 { 1 => Some(DEVICE.to_vec()), 2 => Some(configuration()), 3 => string(value as u8), _ => None },
                    (0x80 | 0x81 | 0x82, 0) => Some(vec![0, 0]),
                    (0x80, 8) => Some(vec![config]),
                    (0x81, 10) => Some(vec![if setup[4] == 1 { alt } else { 0 }]),
                    (0x00, 9) => { config = value as u8; Some(vec![]) }
                    (0x01, 11) => { if setup[4] == 1 { alt = value as u8; streaming.store(alt == 1, SeqCst); } Some(vec![]) }
                    (0x00..=0x02, 1 | 3 | 5) => Some(vec![]),
                    // Sample rate: 48 kHz is the only one, so accept any request and report the truth.
                    (0x22, 1) => Some(vec![]),
                    (0xA2, 0x81..=0x83) => Some(RATE.to_le_bytes()[..3].to_vec()),
                    _ => None,
                };
                let r = match answer {
                    Some(mut a) => { a.truncate(want); let n = if dir == 0 { data.len() } else { a.len() }; let mut r = reply(seq, 0, n as u32, packets, 0); if dir == 1 { r.extend(a); } r }
                    None => reply(seq, -32, 0, packets, 0),
                };
                out.lock().write_all(&r)?;
            }
            2 => {
                let victim = be32(&h, 20);
                // Hold the queue while answering so the audio thread cannot send this transfer as well.
                let mut q = queue.0.lock().unwrap();
                let before = q.urbs.len(); q.urbs.retain(|u| u.seq != victim);
                let status: i32 = if q.urbs.len() < before { -104 } else { 0 };
                let mut r = Vec::with_capacity(48);
                for v in [4, seq, 0, 0, 0, status as u32, 0, 0, 0, 0, 0, 0] { r.extend(v.to_be_bytes()); }
                out.lock().write_all(&r)?;
            }
            _ => return Err(io::Error::other("unknown usbip command")),
        }
    }
}

/// Hands over audio at exactly the pace a real microphone would: one packet per millisecond.
fn pump(queue: &(std::sync::Mutex<Queue>, Condvar), out: &Mutex<TcpStream>, source: &Mutex<Consumer<f32>>, reserve: &AtomicU32, gaps: &AtomicU32) {
    crate::audio_thread();
    let mut source = source.lock();
    let mut follow = Follower::new();
    let mut due = Instant::now();
    let mut pcm = vec![0f32; 48];
    follow.flush(&mut source);
    loop {
        let ms = {
            let mut q = queue.0.lock().unwrap();
            while q.urbs.is_empty() && !q.closed {
                let (guard, wait) = queue.1.wait_timeout(q, Duration::from_millis(100)).unwrap(); q = guard;
                // Nobody is recording: throw the sound away, so the next app starts with what is said then.
                if wait.timed_out() && q.urbs.is_empty() { follow.flush(&mut source); }
            }
            if q.closed { return; }
            q.urbs[0].packets.len() as u32
        };
        let now = Instant::now();
        // After a pause, start a new timeline instead of racing to catch up.
        if due + Duration::from_millis(60) < now { due = now; }
        due += Duration::from_millis(ms as u64);
        if let Some(d) = due.checked_duration_since(now) { thread::sleep(d); }
        let mut q = queue.0.lock().unwrap();
        let Some(u) = q.urbs.pop_front() else { continue };
        let mut data: Vec<u8> = Vec::with_capacity(u.packets.len() * FRAME); let mut desc: Vec<u8> = Vec::with_capacity(u.packets.len() * 16);
        for (offset, room) in &u.packets {
            follow.read(&mut source, &mut pcm, reserve.load(Relaxed) as usize);
            let n = FRAME.min(*room as usize) / 3 * 3;
            for v in &pcm[..n / 3] { data.extend(&((v.clamp(-1.0, 1.0) * 8_388_607.0) as i32).to_le_bytes()[..3]); }
            for v in [*offset, *room, n as u32, 0] { desc.extend(v.to_be_bytes()); }
        }
        data.truncate(u.len as usize);
        let mut r = reply(u.seq, 0, data.len() as u32, u.packets.len() as u32, 0); r.extend(data); r.extend(desc);
        gaps.store(follow.gaps, Relaxed);
        if out.lock().write_all(&r).is_err() { return; }
    }
}
