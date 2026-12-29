//! Offline renderer, used to measure the engine: hush-render out-dir settings.json|preset file.wav..., or hush-render file in out.wav [preset]
use hush_engine::{chain::Chain, check, dsp::*, settings::*};
use std::{path::Path, time::Instant};
fn read(p: &str) -> Vec<f32> {
    let mut r = hound::WavReader::open(p).unwrap(); let s = r.spec(); assert_eq!(s.sample_rate, 48000);
    let x: Vec<f32> = if s.sample_format == hound::SampleFormat::Float { r.samples::<f32>().map(|v| v.unwrap()).collect() } else { let m = (1i64 << (s.bits_per_sample - 1)) as f32; r.samples::<i32>().map(|v| v.unwrap() as f32 / m).collect() };
    x.chunks(s.channels as usize).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect()
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    hush_engine::flush_denormals();
    if a[1] == "check" { let r = check::analyze(&read(&a[2]), &read(&a[3])); println!("{}", serde_json::to_string_pretty(&r).unwrap()); return; }
    if a[1] == "file" {
        // hush-render file in out.wav [preset]: the way the Files page does it.
        use hush_engine::{engine::Ears, files::Files}; let f = Files::start(std::env::temp_dir().join("hush-render"), Ears::none()); let t = Instant::now(); let id = f.add(vec![a[2].clone().into()]).unwrap();
        while f.list()[0].state == "loading" { std::thread::sleep(std::time::Duration::from_millis(5)); }
        println!("loaded and tuned in {:.1} s", t.elapsed().as_secs_f32()); if let Some(p) = a.get(4) { f.set_sound(&id, factory_presets().into_iter().find(|q| q.id == *p).unwrap().sound); }
        let r = f.save(&id, Path::new(&a[3])); let i = &f.list()[0]; println!("{:#?} {:.1} s of sound in {:.1} s", r.map_err(|e| format!("{e:#}")), i.seconds, t.elapsed().as_secs_f32());
        let mut s = i.sound.clone(); s.eq.on = true; s.eq.air_gain = 3.0; let t = Instant::now(); f.set_sound(&id, s); let _ = f.save(&id, &Path::new(&a[3]).with_extension("eq.wav")); println!("tone change in {:.1} s", t.elapsed().as_secs_f32());
        if let Some(r) = &i.report { for n in &r.notes { println!("  {}", n.text); } } return;
    }
    let preset = factory_presets().into_iter().find(|p| p.id == a[2]).map(|p| p.sound);
    let s = preset.unwrap_or_else(|| serde_json::from_str(&std::fs::read_to_string(&a[2]).unwrap()).unwrap()).sanitized();
    std::fs::create_dir_all(&a[1]).unwrap();
    for f in &a[3..] {
        let mut x = read(f); let n = x.len();
        // name.wav may come with name.far.wav, the sound that was playing on the speakers.
        let far = Path::new(f).with_extension("far.wav"); let mut far = if far.exists() { read(far.to_str().unwrap()) } else { vec![] };
        let mut c = Chain::new(true); let mut out = Vec::with_capacity(n);
        x.resize(n + 9600, 0.0); far.resize(x.len(), 0.0);
        let mut took: Vec<f32> = vec![]; let mut trace = String::new();
        for (i, (h, r)) in x.chunks_exact(HOP).zip(far.chunks_exact(HOP)).enumerate() {
            let mut b: Hop = h.try_into().unwrap(); let t = Instant::now();
            c.run(&mut b, r.try_into().unwrap(), &s, true, false);
            if let Ok(p) = std::env::var("PITCH") { use std::io::Write; let _ = writeln!(std::fs::OpenOptions::new().create(true).append(true).open(p).unwrap(), "{} {}", c.read.pitch_in, c.read.pitch_out); }
            took.push(t.elapsed().as_secs_f32() * 1000.0); out.extend_from_slice(&b);
            if i % 50 == 49 && std::env::var("TRACE").is_ok() { let r = &c.read; trace += &format!("{:5.1}s nr{:6.1} room{:5.1} echo{:6.1} hum{:3.0} foc{:6.1} agc{:6.1} sh{:5.1} comp{:5.1} ld{:5.1} lim{:5.1} ess{:5.1} pop{:5.1} vad{:4.1} lufs{:6.1}\n", (i + 1) as f32 / 100.0, r.noise, r.room, r.echo, r.hum, r.focus, r.auto_gain, r.shout, r.compressor, r.loudness, r.limiter, r.de_ess, r.pops, r.vad, r.lufs); }
        }
        let d = c.delay(); let name = Path::new(f).file_name().unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: 48000, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let mut w = hound::WavWriter::create(Path::new(&a[1]).join(name), spec).unwrap();
        for v in &out[d..d + n.min(out.len() - d)] { w.write_sample(*v).unwrap(); }
        w.finalize().unwrap();
        let first = took[0]; took.remove(0); took.sort_by(f32::total_cmp);
        println!("{} delay {:.1} ms, hop {:.2} ms mean, {:.2} p99, {:.2} max (first {first:.0})\n{trace}", name.to_string_lossy(), (d + HOP) as f32 / 48.0, took.iter().sum::<f32>() / took.len() as f32, took[took.len() * 99 / 100], took[took.len() - 1]);
    }
}
