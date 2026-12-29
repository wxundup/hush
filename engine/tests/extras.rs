use hush_engine::{board::{Board, Out}, chain::Chain, clip, dsp::{HOP, Hop, SR}, settings::*};
use std::f32::consts::TAU;

/// A buzz through two resonances: enough like a vowel to have a pitch and a body.
fn vowel(hz: impl Fn(f32) -> f32, secs: f32) -> Vec<f32> {
    let (mut p, mut a, mut b) = (0f32, [0f32; 2], [0f32; 2]);
    (0..(secs * SR) as usize).map(|i| {
        p += hz(i as f32 / SR) / SR; let x = if p >= 1.0 { p -= 1.0; 1.0 } else { 0.0 };
        let mut out = 0.0;
        for (z, f) in [(&mut a, 600.0), (&mut b, 1300.0)] { let r = 0.99f32; let y = x + 2.0 * r * (TAU * f / SR).cos() * z[0] - r * r * z[1]; z[1] = z[0]; z[0] = y; out += y; }
        out * 0.03
    }).collect()
}
fn only(f: impl FnOnce(&mut Sound)) -> Sound {
    let mut s: Sound = serde_json::from_str(r#"{"noise":{"on":false},"room":{"on":false},"hum":{"on":false},"rumble":{"on":false},"pops":{"on":false},"clip":{"on":false},"focus":{"on":false},"autoGain":{"on":false},"loudness":{"on":false},"compressor":{"on":false},"autoTone":{"on":false},"deEss":{"on":false}}"#).unwrap();
    f(&mut s); s
}
fn play(x: &[f32], s: &Sound) -> Vec<f32> {
    let mut c = Chain::new(true); let mut y = vec![];
    for h in x.chunks_exact(HOP) { let mut b: Hop = h.try_into().unwrap(); c.run(&mut b, &[0.0; HOP], s, true, false); y.extend_from_slice(&b); }
    y
}
fn pitch(x: &[f32]) -> f32 {
    let score = |lag: usize| x[..12_000].iter().zip(&x[lag..]).map(|(a, b)| a * b).sum::<f32>();
    let best = (100..700).map(score).fold(f32::MIN, f32::max);
    SR / (100..700).find(|&l| score(l) > best * 0.93 && score(l) >= score(l - 1) && score(l) >= score(l + 1)).unwrap() as f32
}

#[test]
fn pitch_moves_by_the_amount_on_the_slider() {
    for hz in [90.0, 130.0, 220.0] {
        let x = vowel(|_| hz, 1.5);
        for st in [-7.0, -3.0, 0.0, 5.0] {
            if hz * 2f32.powf(st / 12.0) < 75.0 { continue; }
            let y = play(&x, &only(|s| { s.voice.on = true; s.voice.pitch = st; }));
            let got = 12.0 * (pitch(&y[48_000..]) / hz).log2();
            assert!((got - st).abs() < 0.25, "{hz} Hz asked {st}, got {got}");
        }
    }
}

#[test]
fn singing_lands_on_a_note() {
    // 40 cents above A3.
    let y = play(&vowel(|_| 220.0 * 2f32.powf(0.4 / 12.0), 1.5), &only(|s| { s.in_tune.on = true; s.in_tune.speed = 10.0; }));
    let off = 12.0 * (pitch(&y[48_000..]) / 220.0).log2(); assert!(off.abs() < 0.1, "{off} semitones away");
}

#[test]
fn switching_the_voice_changer_never_clicks() {
    let x = vowel(|_| 120.0, 3.0); let mut c = Chain::new(true); let mut y = vec![];
    for (i, h) in x.chunks_exact(HOP).enumerate() { let mut b: Hop = h.try_into().unwrap(); let s = only(|s| { s.voice.on = (i / 40) % 2 == 1; s.voice.pitch = -4.0; }); c.run(&mut b, &[0.0; HOP], &s, true, false); y.extend_from_slice(&b); }
    let step = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(step(&y) < step(&x) * 1.5, "{} against {}", step(&y), step(&x));
}

#[test]
fn a_sound_plays_once_and_loud_voice_plus_sound_stays_under_the_ceiling() {
    let b = Board::default(); b.set("a", vec![20_000; 9600]); b.play("a", 6.0);
    let (mut lim, mut me, mut top, mut sum) = (Out::new(), [0f32; HOP], 0f32, 0f32);
    for _ in 0..60 { let mut x: Hop = [0.8; HOP]; b.mix(&mut x, &mut me, &mut lim, -1.5, false); top = x.iter().fold(top, |a, v| a.max(v.abs())); sum += me.iter().sum::<f32>(); }
    assert!(b.playing().is_empty() && top <= 0.8415, "peak {top}"); assert_eq!(sum, 0.0, "nobody asked to hear it");
}

#[test]
fn sounds_keep_their_pitch_and_length_at_any_sample_rate() {
    for rate in [8000u32, 22_050, 44_100, 96_000] {
        let x: Vec<f32> = (0..rate).map(|i| (TAU * 1000.0 * i as f32 / rate as f32).sin()).collect(); let y = clip::to_48k(&x, rate);
        assert_eq!(y.len(), 48_000);
        let worst = (2000..46_000).map(|i| (y[i] - (TAU * 1000.0 * i as f32 / SR).sin()).abs()).fold(0.0, f32::max); assert!(worst < 0.01, "{rate}: {worst}");
    }
}

#[test]
fn recordings_and_the_last_half_minute_reach_the_disk() {
    let d = std::env::temp_dir().join(format!("hush-rec-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
    let b = Board::default(); assert!(b.save_last(&d.join("x.wav")).is_err());
    b.start_file(d.join("r.wav")).unwrap();
    for i in 0..3300 { b.keep(&[(i % 100) as f32 / 200.0; HOP]); if i % 100 == 0 { std::thread::sleep(std::time::Duration::from_millis(40)); } }
    let p = b.stop_file().unwrap().unwrap(); b.save_last(&d.join("l.wav")).unwrap();
    assert_eq!(hound::WavReader::open(p).unwrap().len(), 3300 * HOP as u32);
    let mut r = hound::WavReader::open(d.join("l.wav")).unwrap(); assert_eq!(r.len(), 48_000 * 30);
    let first = r.samples::<i32>().next().unwrap().unwrap() as f32 / 8_388_607.0; assert!((first - 0.0).abs() < 1e-3, "oldest sample {first}");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn nothing_said_while_the_key_is_up_gets_out() {
    let bare = only(|_| {}); let voice = only(|s| { s.voice.on = true; s.voice.pitch = -4.0; });
    for (name, a, b) in [("bare", &bare, &bare), ("full", &Sound::default(), &Sound::default()), ("voice", &voice, &voice), ("voice on while shut", &bare, &voice), ("voice off while shut", &voice, &bare)] {
        let mut c = Chain::new(true); let x = vowel(|_| 120.0, 4.0); let (mut leak, mut heard) = (0f32, 0f32);
        for (i, h) in x.chunks_exact(HOP).enumerate() {
            // Quiet while the key is down, talking while it is up, then the other way round.
            let shut = (100..200).contains(&i); let s = if i < 150 { a } else { b };
            let mut y: Hop = if shut || i >= 230 { h.try_into().unwrap() } else { [0.0; HOP] }; c.run(&mut y, &[0.0; HOP], s, true, shut);
            for v in y { if i < 225 { leak = leak.max(v.abs()); } else { heard = heard.max(v.abs()); } }
        }
        assert!(leak < 1e-4 && leak < heard * 0.01, "{name}: leaked {leak}, heard {heard}");
    }
}

#[test]
fn mute_leaves_nothing_behind_and_removing_a_loud_sound_stays_under_the_ceiling() {
    let b = Board::default(); let (mut out, mut me) = (Out::new(), [0f32; HOP]);
    for _ in 0..5 { b.mix(&mut [0.5; HOP], &mut me, &mut out, -1.5, false); }
    for i in 0..5 { let mut x: Hop = [0.5; HOP]; b.mix(&mut x, &mut me, &mut out, -1.5, true); if i > 1 { assert!(x.iter().all(|v| *v == 0.0)); } }
    let mut x: Hop = [0.0; HOP]; b.mix(&mut x, &mut me, &mut out, -1.5, false); assert!(x.iter().all(|v| *v == 0.0), "sound from a muted moment came out");
    b.set("a", vec![30_000; 48_000]); b.play("a", 12.0); b.mix(&mut [0.0; HOP], &mut me, &mut out, -1.5, false); b.remove("a");
    for _ in 0..5 { let mut x: Hop = [0.0; HOP]; b.mix(&mut x, &mut me, &mut out, -1.5, false); assert!(x.iter().all(|v| v.abs() <= 0.8415)); }
}

#[test]
fn a_recording_never_replaces_another_and_owns_up_to_a_slow_disk() {
    let d = std::env::temp_dir().join(format!("hush-new-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let p = d.join("a.wav");
    let b = Board::default(); b.start_file(p.clone()).unwrap(); assert!(b.start_file(d.join("b.wav")).is_err());
    // Two minutes at once is far more than any disk takes in.
    for _ in 0..12_000 { b.keep(&[0.1; HOP]); }
    let slow = b.file_failed(); let told = b.stop_file().unwrap().is_err(); let n = hound::WavReader::open(&p).unwrap().len();
    assert_eq!(slow, told); assert_eq!(slow, n < 12_000 * HOP as u32, "{n} samples saved, failure told: {told}"); assert_eq!(n % HOP as u32, 0);
    let e = b.start_file(p.clone()).unwrap_err(); assert_eq!(e.downcast_ref::<std::io::Error>().unwrap().kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(hound::WavReader::open(&p).unwrap().len(), n);
    let _ = std::fs::remove_dir_all(d);
}
