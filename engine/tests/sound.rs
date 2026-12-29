use hush_engine::{chain::Chain, dsp::{Coef, HOP, Hop, SR}, settings::*};
use std::f32::consts::PI;

fn tone(f: f32, amp: f32, secs: f32) -> Vec<f32> { (0..(secs * SR) as usize).map(|i| amp * (2.0 * PI * f * i as f32 / SR).sin()).collect() }
fn play(x: &[f32], s: &Sound, on: bool) -> (Vec<f32>, usize) {
    let mut c = Chain::new(true); let mut y = vec![];
    for h in x.chunks_exact(HOP) { let mut b: Hop = h.try_into().unwrap(); c.run(&mut b, &[0.0; HOP], s, on, false); y.extend_from_slice(&b); }
    (y, c.delay())
}
fn rms(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt() }

#[test]
fn switched_off_the_mic_passes_through_untouched() {
    let x = tone(440.0, 0.3, 1.0);
    let (y, d) = play(&x, &Sound::default(), false);
    let worst = (24_000..y.len()).map(|i| (y[i] - x[i - d]).abs()).fold(0.0, f32::max);
    assert!(worst < 1e-5, "error {worst}");
}

#[test]
fn huge_boost_never_passes_the_ceiling() {
    let mut s = Sound::default();
    s.noise.on = false; s.focus.on = false; s.auto_gain.on = false; s.loudness.on = false; s.boost.on = true; s.boost.gain = 30.0;
    let x: Vec<f32> = tone(180.0, 0.4, 2.0).iter().enumerate().map(|(i, v)| if (i / 9600) % 2 == 0 { *v } else { v * 0.1 }).collect();
    let (y, _) = play(&x, &s, true);
    let top = y.iter().fold(0f32, |a, v| a.max(v.abs()));
    assert!(top <= 10f32.powf(s.limiter.ceiling / 20.0) * 1.001, "peak {top}");
}

#[test]
fn factory_presets_are_inside_their_own_limits() {
    for p in factory_presets() { assert_eq!(p.sound.clone().sanitized(), p.sound, "{}", p.id); }
}

#[test]
fn old_or_broken_settings_still_load() {
    let s: Sound = serde_json::from_str(r#"{"noise":{"on":false},"autoGain":{"maxBoost":9000}}"#).unwrap();
    let s = s.sanitized();
    assert!(!s.noise.on && s.auto_gain.max_boost <= 40.0 && s.limiter == Sound::default().limiter);
}

#[test]
fn drawn_curve_matches_what_you_hear() {
    // The equalizer graph uses `response`; a real tone must agree with it.
    for c in [Coef::shelf(120.0, 9.0, false), Coef::peaking(1000.0, 1.0, -8.0), Coef::shelf(9000.0, 6.0, true)] {
        for f in [80.0, 1000.0, 12_000.0] {
            let mut b = hush_engine::dsp::Biquad::new(c); let x = tone(f, 0.1, 0.5); let y: Vec<f32> = x.iter().map(|v| b.run(*v)).collect();
            let real = 20.0 * (rms(&y[12_000..]) / rms(&x[12_000..])).log10();
            assert!((real - c.response(f)).abs() < 0.1, "{f} Hz: {real} against {}", c.response(f));
        }
    }
}

#[test]
fn recording_a_test_does_not_block_the_level_feed() {
    // No such device, so this never opens a real microphone.
    let nowhere = Devices { input: "none".into(), output: "none".into(), ..Default::default() };
    let e = std::sync::Arc::new(hush_engine::engine::Engine::start(Sound::default(), nowhere, None));
    let (tx, rx) = std::sync::mpsc::channel();
    let a = e.clone();
    std::thread::spawn(move || { a.frame(); a.record_take(); let on = a.frame().recording; a.stop_take(); let _ = tx.send((on, a.frame().recording)); });
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok((true, false)));
}
