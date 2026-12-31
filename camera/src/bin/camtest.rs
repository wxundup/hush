//! For development. `camtest fake [seconds] [lenient] [bright]` plugs in a pretend webcam with a real one's faults,
//! fed from recorded pictures. `camtest probe [seconds]` lists the cameras and tries them.
use hush_camera::{capture::{self, Device}, hardware, usbcam::*};
use std::{collections::HashMap, time::{Duration, Instant}};

/// Motion JPEG files made with ffmpeg, cut into pictures.
fn pictures(f: &str) -> Vec<Vec<u8>> { let b = std::fs::read(f).unwrap_or_default(); let mut v = vec![]; let mut from = 0; let mut i = 0; while i + 1 < b.len() { if b[i] == 0xFF && b[i + 1] == 0xD9 { v.push(b[from..i + 2].to_vec()); from = i + 2; i += 1; } i += 1; } v }
/// Drops the decoding tables, as many webcams do.
fn bare(j: &[u8]) -> Vec<u8> { let mut o = j[..2].to_vec(); let mut i = 2; while i + 4 <= j.len() && j[i] == 0xFF { let n = 2 + u16::from_be_bytes([j[i + 2], j[i + 3]]) as usize; if j[i + 1] == 0xDA { break; } if j[i + 1] != 0xC4 { o.extend(&j[i..i + n]); } i += n; } o.extend(&j[i..]); o }

struct Webcam { due: Instant, n: usize, dark: bool, sets: HashMap<(u32, u32), Vec<Vec<u8>>>, raw: Vec<u8> }
impl Feed for Webcam { fn next(&mut self, a: Ask, knobs: &[Knob], out: &mut Vec<u8>) -> bool {
    let k = |u, s| knobs.iter().find(|k| k.unit == u && k.selector == s).map_or(0, |k| k.cur);
    // In the dark, automatic exposure that may slow down halves the speed. The sensor itself tops out at 48 pictures a second.
    let mut each = Duration::from_nanos(a.interval as u64 * 100).max(Duration::from_micros(20_833)); if self.dark && k(1, 2) != 1 && k(1, 3) == 1 { each = each.max(Duration::from_micros(66_667)); }
    if k(1, 2) == 1 { each = each.max(Duration::from_micros(k(1, 4) as u64 * 100)); }
    let now = Instant::now(); if self.due + Duration::from_millis(200) < now { self.due = now; } self.due += each; if let Some(d) = self.due.checked_duration_since(now) { std::thread::sleep(d); } self.n += 1; out.clear();
    if a.pixel == Pixel::Mjpg { let Some(s) = self.sets.get(&(a.w, a.h)).filter(|s| !s.is_empty()) else { return false }; let i = self.n % (s.len() * 2 - 1).max(1); out.extend(&s[if i < s.len() { i } else { s.len() * 2 - 2 - i }]); }
    else { let n = a.bytes(); if self.raw.len() < n { out.resize(n, 128); } else { let c = self.raw.len() / n; let i = self.n % c; out.extend(&self.raw[i * n..i * n + n]); } }
    true } }

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let secs = a.get(1).and_then(|v| v.parse().ok()).unwrap_or(30u64); let has = |s: &str| a.iter().any(|x| x == s);
    if a.first().is_some_and(|x| x == "fake") {
        let k = |unit, selector, bit, len, min, max, step, def| Knob { unit, selector, bit, len, min, max, step, def, cur: def }; let dir = std::env::var("HUSH_FAKE").unwrap_or("target/cam".into());
        let m = Model { name: "Budget Webcam".into(), maker: "Generic".into(), serial: "FAKE1".into(), vendor: 0x1209, product: 0x0003, bus_id: "1-3", lenient: has("lenient"),
            knobs: vec![k(1, 2, 1, 1, 1, 8, 9, 8), k(1, 3, 2, 1, 0, 1, 1, 1), k(1, 4, 3, 4, 10, 2500, 1, 333), k(1, 6, 5, 2, 0, 250, 5, 30), k(1, 8, 17, 1, 0, 1, 1, 1), k(2, 2, 0, 2, 0, 255, 1, 128), k(2, 3, 1, 2, 0, 255, 1, 128), k(2, 7, 3, 2, 0, 255, 1, 128), k(2, 8, 4, 2, 0, 255, 1, 128), k(2, 4, 9, 2, 0, 255, 1, 64), k(2, 5, 10, 1, 0, 2, 1, 2), k(2, 10, 6, 2, 2000, 7500, 10, 4000), k(2, 11, 12, 1, 0, 1, 1, 1)],
            formats: vec![Format { pixel: Pixel::Mjpg, sizes: vec![Size::new(640, 480, &[30, 15]), Size::new(1280, 720, &[30, 15]), Size::new(1920, 1080, &[30, 15])].into_iter().chain(has("4k").then(|| Size::new(3840, 2160, &[30]))).collect() }, Format { pixel: Pixel::Yuy2, sizes: vec![Size::new(640, 480, &[30, 15]), Size::new(1280, 720, &[10, 5])] }] };
        let sets = [((640, 480), "fake480.mjpg"), ((1280, 720), "fake720.mjpg"), ((1920, 1080), "fake1080.mjpg"), ((3840, 2160), "fake2160.mjpg")].map(|(s, f)| (s, pictures(&format!("{dir}/{f}")).iter().map(|j| bare(j)).collect())).into();
        let c = UsbCam::start(m, Webcam { due: Instant::now(), n: 0, dark: !has("bright"), sets, raw: std::fs::read(format!("{dir}/fake480.yuy2")).unwrap_or_default() }, 47_899)?;
        let end = Instant::now() + Duration::from_secs(secs); let mut last = (0, c.knobs().iter().map(|k| k.cur).collect::<Vec<_>>());
        while Instant::now() < end { std::thread::sleep(Duration::from_secs(1)); let n = c.sent.load(std::sync::atomic::Ordering::Relaxed); let v = c.knobs().iter().map(|k| k.cur).collect::<Vec<_>>(); if n != last.0 || v != last.1 { println!("sent {} {:?} knobs {v:?}", n - last.0, c.asked()); } last = (n, v); }
        return Ok(());
    }
    // Only reads what each camera says about itself over USB. Does not open any of them.
    if a.first().is_some_and(|x| x == "sheet") { for f in capture::list()? { println!("{} {:04x?}:{:04x?}\n  {:?}", f.name, f.vendor, f.product, hardware::read(&f.id)); } return Ok(()); }
    if a.first().is_some_and(|x| x == "live") {
        use hush_camera::live::*; let setup: Setup = a.iter().find(|x| x.starts_with('{')).map(|j| serde_json::from_str(j).unwrap()).unwrap_or_default();
        let l = Live::start(setup, std::sync::Arc::new(|j| { let _ = std::fs::write("target/cam/preview.jpg", j); }), true); println!("port {}", l.plug()?); let look = has("watch"); let end = Instant::now() + Duration::from_secs(secs); let mut n = 0;
        if has("test") { l.watch(Some(Watch { w: 960, h: 540, wipe: 0.5 })); std::thread::sleep(Duration::from_secs(2)); l.test(true); }
        while Instant::now() < end { if look { l.watch(Some(Watch { w: 960, h: 540, wipe: 0.5 })); } std::thread::sleep(Duration::from_millis(500)); n += 1; if n % 2 == 0 { let s = l.status(); println!("{:?} {:?} used {} asked {:?} in {:.1} out {:.1} delay {:.1} work {:.1} face {:?} {:?} {:?} {:?}", s.phase, s.mode.map(|m| (m.kind, m.w, m.h, m.fps)), s.used, s.asked, s.fps, s.sent, s.delay, s.work, s.face, s.progress, s.error, s.warning); } if has("cover") && n % 10 == 0 { l.cover(n % 20 == 10); } }
        for r in l.setup().rigs { println!("{r:?}"); } return Ok(());
    }
    // dial <name of camera> <dial> <value>; the dial "slow" is whether it may slow down in dim light, 0 or 1
    if a.first().is_some_and(|x| x == "dial") { let f = capture::list()?.into_iter().find(|f| f.name.contains(&a[1])).unwrap(); let d = Device::open(&f.id)?; if a[2] == "slow" { if let Some(v) = a.get(3) { d.dials().set_may_slow(v == "1"); } println!("{:?}", d.dials().may_slow()); return Ok(()); } if let Some(v) = a.get(3) { d.dials().set(Box::leak(a[2].clone().into_boxed_str()), v.parse()?, false)?; } println!("{:?}", d.dials().all().iter().find(|x| x.id == a[2]).map(|x| x.value)); return Ok(()); }
    for f in capture::list()? {
        println!("{} [{}]\n  {}", f.name, f.key(), f.id); match hardware::read(&f.id) { Ok(s) => println!("  {s:?}"), Err(e) => println!("  no sheet: {e}") }
        let d = Device::open(&f.id)?; println!("  modes {:?}", d.modes); let dials = d.dials(); for x in dials.all() { println!("  {x:?}"); } println!("  may slow {:?} mains {:?}", dials.may_slow(), dials.mains());
        if has("list") { continue; }
        let modes = d.modes.clone(); drop(dials); drop(d);
        for (m, lock) in modes.iter().flat_map(|m| [(*m, false), (*m, true)]) {
            let c = match Device::open(&f.id).and_then(|d| d.play(m)) { Ok(c) => c, Err(e) => { println!("  {m:?}: {e}"); continue; } }; if lock { c.dials.set_may_slow(false); } else { c.dials.set_may_slow(true); }
            let t = Instant::now(); let first = c.next(Duration::from_secs(4))?; let wait = t.elapsed(); let (mut n, mut wire, mut clocks) = (0, 0, vec![]); let t = Instant::now(); while t.elapsed() < Duration::from_millis(1500) { if let Some(p) = c.next(Duration::from_millis(500))? { n += 1; wire += p.wire; clocks.push(p.clock); c.recycle(p); } }
            let span = clocks.last().unwrap_or(&0.0) - clocks.first().unwrap_or(&0.0); println!("  {:?} {}x{} {:>4} lock {lock}: first {:?} after {wait:?}, {:.1} fps, camera clock {:.1}, {} KB each, damaged {}", m.kind, m.w, m.h, m.fps, first.map(|p| p.input), n as f32 / t.elapsed().as_secs_f32(), (n - 1) as f64 / span, wire / n.max(1) / 1000, c.damaged());
        }
    }
    Ok(())
}
