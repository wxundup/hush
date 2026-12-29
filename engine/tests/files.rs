use hush_engine::{dsp::SR, engine::Ears, files::{Files, Info}, settings::*};
use std::{f32::consts::TAU, path::PathBuf, time::{Duration, Instant}};

fn dir(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("hush-files-{n}-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d }
fn write(p: &PathBuf, rate: u32, x: &[f32]) { let mut w = hound::WavWriter::create(p, hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float }).unwrap(); for v in x { w.write_sample(*v).unwrap(); } w.finalize().unwrap(); }
fn read(p: &PathBuf) -> Vec<f32> { hound::WavReader::open(p).unwrap().samples::<i32>().map(|v| v.unwrap() as f32 / 8_388_607.0).collect() }
/// Syllables of a buzzing tone with pauses, enough like speech to be measured.
fn talk(secs: f32) -> Vec<f32> { (0..(secs * SR) as usize).map(|i| { let t = i as f32 / SR; let on = (t * 0.4).fract() < 0.7; let e = if on { (TAU * 2.0 * t).sin().abs() } else { 0.0 }; (1..12).map(|h| (TAU * 130.0 * h as f32 * t).sin() / h as f32).sum::<f32>() * 0.12 * e + ((i as u32).wrapping_mul(2_654_435_761) >> 16) as f32 / 65_536.0 * 0.002 }).collect() }
fn only() -> Sound { serde_json::from_str(r#"{"noise":{"on":true,"amount":0.5,"engine":"fast"},"room":{"on":false},"hum":{"on":false},"rumble":{"on":false},"pops":{"on":false},"clip":{"on":false},"focus":{"on":false},"autoGain":{"on":false},"loudness":{"on":false},"compressor":{"on":false},"autoTone":{"on":false},"deEss":{"on":false}}"#).unwrap() }
fn wait(f: &Files, ok: impl Fn(&Info) -> bool) -> Info { let t = Instant::now(); loop { let i = f.list().remove(0); if ok(&i) { return i; } assert!(t.elapsed() < Duration::from_secs(60), "stuck at {} {}", i.state, i.progress); std::thread::sleep(Duration::from_millis(10)); } }

#[test]
fn a_long_file_comes_out_whole_in_place_and_without_seams() {
    let d = dir("whole"); let x = talk(65.0); write(&d.join("in.wav"), 48_000, &x);
    let f = Files::start(d.join("work"), Ears::none()); let id = f.add(vec![d.join("in.wav")]).unwrap();
    wait(&f, |i| i.report.is_some()); f.set_sound(&id, only()); f.save(&id, &d.join("out.wav")).unwrap(); let y = read(&d.join("out.wav"));
    assert_eq!(y.len(), x.len());
    // Lined up: shifting it either way only makes it match worse.
    let same = |s: usize| (480_000..528_000).map(|i| y[i] * x[i + s - 100]).sum::<f32>(); let best = (0..200).max_by(|a, b| same(*a).total_cmp(&same(*b))).unwrap(); assert!((97..=103).contains(&best), "off by {}", best as i32 - 100);
    // The warm-up before the first word must not be heard.
    assert!(y[..240].iter().all(|v| v.abs() < 0.02), "click at the start");
    // Pieces meet every 20 seconds.
    let bend = |v: &[f32], c: usize| (c - 240..c + 720).map(|i| (v[i] - 2.0 * v[i - 1] + v[i - 2]).abs()).fold(0f32, f32::max);
    for c in [960_000, 1_920_000, 2_880_000] { assert!(bend(&y, c) < bend(&x, c) * 1.5 + 0.01, "seam at {c}"); }
    // Only the fast half runs again for a change of level, and only its own settings change the result.
    let mut s = only(); s.limiter.ceiling = -12.0; f.set_sound(&id, s); f.save(&id, &d.join("low.wav")).unwrap(); assert!(read(&d.join("low.wav")).iter().all(|v| v.abs() <= 0.2513));
    for e in ["mp3", "m4a"] { let p = d.join(format!("out.{e}")); f.save(&id, &p).unwrap(); let n = std::cell::Cell::new(0usize); hush_engine::clip::decode(&p, &mut |x| { n.set(n.get() + x.len()); Ok(()) }, &|_| {}).unwrap(); assert!(n.get().abs_diff(x.len()) < 9600, "{e} has {} samples", n.get()); }
    assert!(f.save(&id, &d.join("out.xyz")).is_err()); assert!(!std::fs::read_dir(&d).unwrap().any(|f| f.unwrap().file_name().to_string_lossy().contains(".part.")));
    let (n, wrong) = f.save_all(&d, "wav"); assert_eq!((n, wrong.len()), (1, 0)); f.save_all(&d, "wav"); assert!(d.join("in (clean).wav").exists() && d.join("in (clean 2).wav").exists());
    drop(f); std::thread::sleep(Duration::from_millis(300)); assert_eq!(std::fs::read_dir(d.join("work")).unwrap().count(), 0, "working files left behind"); let _ = std::fs::remove_dir_all(d);
}

#[test]
fn bad_files_say_why_and_never_block_the_good_ones() {
    let d = dir("bad"); std::fs::write(d.join("a.mp3"), b"not sound").unwrap(); write(&d.join("b.wav"), 48_000, &[0.0; 96_000]); write(&d.join("c.wav"), 48_000, &[0.1; 100]); write(&d.join("d.wav"), 44_100, &talk(1.2)[..44_100]);
    let f = Files::start(d.join("work"), Ears::none()); f.add(vec![d.join("a.mp3"), d.join("b.wav"), d.join("c.wav"), d.join("gone.wav"), d.join("d.wav")]).unwrap();
    let t = Instant::now(); while f.list()[4].report.is_none() { assert!(t.elapsed() < Duration::from_secs(30)); std::thread::sleep(Duration::from_millis(10)); }
    let l = f.list(); for i in &l[..4] { assert!(i.state == "failed" && i.error.as_ref().is_some_and(|e| !e.is_empty()), "{}", i.name); }
    let mut s = l[4].sound.clone(); s.noise.engine = NoiseEngine::Fast; f.set_sound(&l[4].id, s); f.save(&l[4].id, &d.join("out.wav")).unwrap(); assert_eq!(read(&d.join("out.wav")).len(), 48_000);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn saving_leaves_neighbouring_files_alone() {
    let d = dir("near"); write(&d.join("in.wav"), 48_000, &talk(1.0)); for n in ["wanted.part.wav", "wanted.part.xyz"] { std::fs::write(d.join(n), b"mine").unwrap(); }
    let f = Files::start(d.join("work"), Ears::none()); let id = f.add(vec![d.join("in.wav")]).unwrap(); wait(&f, |i| i.report.is_some()); f.set_sound(&id, only());
    f.save(&id, &d.join("wanted.wav")).unwrap(); assert!(f.save(&id, &d.join("wanted.xyz")).is_err());
    for n in ["wanted.part.wav", "wanted.part.xyz"] { assert_eq!(std::fs::read(d.join(n)).ok().as_deref(), Some(&b"mine"[..]), "{n}"); }
    let mut all: Vec<_> = std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect(); all.sort(); assert_eq!(all, ["in.wav", "wanted.part.wav", "wanted.part.xyz", "wanted.wav", "work"]);
    drop(f); let _ = std::fs::remove_dir_all(d);
}

#[test]
fn broken_samples_do_not_silence_the_rest() {
    let d = dir("nan"); let mut x = talk(3.0); for (i, v) in [(30_000, f32::NAN), (60_000, f32::INFINITY), (90_000, 1e30)] { x[i] = v; } write(&d.join("in.wav"), 48_000, &x);
    let f = Files::start(d.join("work"), Ears::none()); let id = f.add(vec![d.join("in.wav")]).unwrap(); wait(&f, |i| i.report.is_some()); f.set_sound(&id, only()); f.save(&id, &d.join("out.wav")).unwrap();
    let (y, p) = (read(&d.join("out.wav")), |v: &[f32]| v.iter().map(|v| v * v).sum::<f32>() / v.len() as f32); assert!(p(&y[100_000..]) > p(&x[100_000..]) * 0.3, "{} of {}", p(&y[100_000..]), p(&x[100_000..]));
    drop(f); let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_file_cut_short_still_opens_and_says_so() {
    let d = dir("cut"); write(&d.join("whole.wav"), 48_000, &talk(4.0)); let b = std::fs::read(d.join("whole.wav")).unwrap(); std::fs::write(d.join("cut.wav"), &b[..b.len() / 2]).unwrap();
    let f = Files::start(d.join("work"), Ears::none()); f.add(vec![d.join("whole.wav"), d.join("cut.wav")]);
    let t = Instant::now(); while f.list().iter().any(|i| i.report.is_none()) { assert!(t.elapsed() < Duration::from_secs(30)); std::thread::sleep(Duration::from_millis(10)); }
    let l = f.list(); let says = |i: &Info| i.report.as_ref().unwrap().notes.iter().any(|n| n.id == "end"); assert!(!says(&l[0])); assert!(says(&l[1]) && (l[1].seconds - 2.0).abs() < 0.05, "{}", l[1].seconds);
    f.tune(&l[1].id).unwrap(); assert!(says(&f.list()[1]), "forgotten after tuning again");
    drop(f); let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_very_short_file_is_measured_without_made_up_silence() {
    let d = dir("short"); write(&d.join("in.wav"), 48_000, &(0..4800).map(|i| (TAU * 200.0 * i as f32 / SR).sin() * 0.1).collect::<Vec<_>>());
    let f = Files::start(d.join("work"), Ears::none()); f.add(vec![d.join("in.wav")]); let r = wait(&f, |i| i.report.is_some()).report.unwrap();
    assert!(r.noise_db > -40.0 && r.voice_db.is_finite(), "floor {} voice {}", r.noise_db, r.voice_db);
    drop(f); let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_decoder_that_panics_is_only_an_error() {
    let d = dir("panic"); write(&d.join("in.wav"), 48_000, &talk(0.5));
    assert!(hush_engine::clip::decode(&d.join("in.wav"), &mut |_| panic!("on purpose"), &|_| {}).is_err()); let _ = std::fs::remove_dir_all(d);
}
