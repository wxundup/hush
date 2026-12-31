//! The picture path on this PC's graphics card. Skipped where there is none.
use hush_camera::{face::{Face, Half, SIZES}, gpu::{Gpu, Input}, look::*, studio::Studio, usbcam::Pixel};

/// A gray room with a lighter square, plus noise that changes every picture.
fn noisy(n: u32, w: usize, h: usize, amount: i32) -> Vec<u8> { let mut s = n.wrapping_mul(7919) + 1; let mut v = vec![128u8; w * h * 3 / 2]; for y in 0..h { for x in 0..w { s = s.wrapping_mul(1664525).wrapping_add(1013904223); let k = ((s >> 24) as i32 + (s >> 16 & 255) as i32 - 255) * amount / 255; let b = if (w / 3..w / 2).contains(&x) && (h / 3..h / 2).contains(&y) { 150 } else { 90 }; v[y * w + x] = (b + k).clamp(16, 235) as u8; } } v }
fn spread(v: &[u8], w: usize) -> f32 { let d: Vec<f32> = (20..100).flat_map(|y| (20..180).map(move |x| (x, y))).map(|(x, y)| v[y * w + x] as f32).collect(); let m = d.iter().sum::<f32>() / d.len() as f32; (d.iter().map(|x| (x - m).powi(2)).sum::<f32>() / d.len() as f32).sqrt() }
fn off() -> Look { let mut l = Look::default(); for f in [&mut l.detail.on, &mut l.skin.on, &mut l.light.on, &mut l.white.on, &mut l.blur.on, &mut l.room.on, &mut l.color.on, &mut l.lens.on] { *f = false; } l }

#[test]
fn cleans_passes_through_and_covers_every_format() {
    let Ok(g) = Gpu::new() else { eprintln!("no graphics card here"); return }; let (w, h) = (640usize, 480usize); let run = |look: &Look| { let mut s = Studio::new(g.clone(), Input::Nv12, (640, 480), (640, 480)); let mut o = vec![]; for n in 0..12 { s.picture(&noisy(n, w, h, 24), look, None, None, 1.0 / 30.0).unwrap(); } s.path.export(false, Pixel::Nv12, 640, 480, &mut o).unwrap(); o };
    let raw = spread(&noisy(3, w, h, 24), w); let clean = run(&off()); let same = run(&Look { strength: 0.0, ..Look::default() });
    assert!(spread(&clean, w) < raw * 0.2, "noise {raw} only fell to {}", spread(&clean, w)); assert!((spread(&same, w) / raw - 1.0).abs() < 0.25, "switched off must leave the picture alone");
    // The square keeps its brightness and its edge.
    let at = |v: &[u8], x: usize, y: usize| v[y * w + x] as i32; assert!((at(&clean, w * 5 / 12, h * 5 / 12) - 150).abs() < 6); assert!((at(&clean, w / 3 + 3, h * 5 / 12) - at(&clean, w / 3 - 4, h * 5 / 12)) > 45);
    for (input, bytes) in [(Input::Rgba, 640 * 480 * 4), (Input::Yuy2, 640 * 480 * 2), (Input::Planes(320, 480), 640 * 480 * 2), (Input::Planes(320, 240), 640 * 480 * 3 / 2)] {
        let mut s = Studio::new(g.clone(), input, (640, 480), (1280, 720)); let gray = vec![128u8; bytes]; for _ in 0..3 { s.picture(&gray, &off(), None, None, 1.0 / 30.0).unwrap(); } s.path.between(); let mut o = vec![];
        for mid in [false, true] { s.path.export(mid, Pixel::Yuy2, 1280, 720, &mut o).unwrap(); assert_eq!(o.len(), 1280 * 720 * 2); let y = o[1280 * 360 * 2 + 1280] as i32; assert!((y - 126).abs() < 6, "{input:?} gray became {y}"); }
        let mut seen = vec![]; s.path.preview(false, 320, 180, 0.5).open(&mut seen).unwrap(); assert_eq!(seen.len(), 320 * 180 * 4); assert!(s.picture(&gray[..100], &off(), None, None, 0.03).is_err());
    }
}
#[test]
fn every_preset_renders() { let Ok(g) = Gpu::new() else { return }; for p in presets() { assert_eq!(p.look, p.look.clone().sanitized(), "{} is out of range", p.id); let mut s = Studio::new(g.clone(), Input::Nv12, (640, 480), (640, 480)); let mut o = vec![]; for n in 0..4 { s.picture(&noisy(n, 640, 480, 10), &p.look, None, None, 0.03).unwrap(); } s.path.export(false, Pixel::Nv12, 640, 480, &mut o).unwrap(); let y = o[..640 * 480].iter().map(|v| *v as u32).sum::<u32>() / (640 * 480); assert!((60..190).contains(&y), "{}: {y}", p.id); } }
#[test]
fn other_programs_get_the_picture_and_can_lay_theirs_on_top() {
    let Ok(g) = Gpu::new() else { eprintln!("no graphics card here"); return }; let (w, h) = (640usize, 480usize); let look = Look { strength: 0.0, ..Look::default() };
    // Red on the left half, blue on the right.
    let camera: Vec<u8> = (0..w * h).flat_map(|i| if i % w < w / 2 { [200, 0, 0, 255] } else { [0, 0, 200, 255] }).collect(); let mut s = Studio::new(g.clone(), Input::Rgba, (640, 480), (640, 480)); for _ in 0..3 { s.picture(&camera, &look, None, None, 0.03).unwrap(); }
    let near = |a: &[u8], b: [i32; 3]| a.iter().zip(b).all(|(a, b)| (*a as i32 - b).abs() < 8);
    for (fw, fh) in [(640usize, 480usize), (320, 180), (1920, 1080)] { for raw in [false, true] { for bgr in [false, true] {
        let mut o = vec![0u8; fw * fh * 3]; s.path.pixels(fw as u32, fh as u32, bgr, raw, &mut o).unwrap(); let at = |x: usize| { let i = (fh / 2 * fw + x) * 3; &o[i..i + 3] }; let (red, blue) = if bgr { ([0, 0, 200], [200, 0, 0]) } else { ([200, 0, 0], [0, 0, 200]) };
        assert!(near(at(fw / 8), red) && near(at(fw * 7 / 8), blue), "{fw}x{fh} raw {raw} bgr {bgr}: {:?} {:?}", at(fw / 8), at(fw * 7 / 8));
    } } }
    let green = g.picture(2, 2, &[0, 255, 0, 255].repeat(4)); let light = |s: &mut Studio, x: usize, y: usize| { let mut o = vec![]; s.path.export(false, Pixel::Nv12, 640, 480, &mut o).unwrap(); o[y * w + x] as i32 };
    let bare = light(&mut s, 160, 120); let lower = light(&mut s, 160, 360); let full = { s.path.paint(false, &[(&green, [0.0, 0.0, 0.5, 0.5], 1.0)]); light(&mut s, 160, 120) }; assert!(full > bare + 60, "{bare} to {full}"); assert!((light(&mut s, 160, 360) - lower).abs() < 3, "below the layer nothing changes");
    s.path.paint(false, &[(&green, [0.0, 0.0, 0.5, 0.5], 0.5)]); let half = light(&mut s, 160, 120); assert!((half - (bare + full) / 2).abs() < 25, "half opacity gave {half} between {bare} and {full}");
    // Pictures for other programs never contain layers, or a detector would find its own boxes.
    let mut o = vec![0u8; w * h * 3]; s.path.pixels(640, 480, false, false, &mut o).unwrap(); let i = (120 * w + 160) * 3; assert!(near(&o[i..i + 3], [200, 0, 0]));
    s.path.paint(false, &[]); assert!((light(&mut s, 160, 120) - bare).abs() < 3);
}
#[test]
fn the_redrawn_face_lands_on_the_face() {
    let Ok(g) = Gpu::new() else { eprintln!("no graphics card here"); return }; let (w, h) = (1920usize, 1080usize); let gray = vec![110u8; w * h * 4]; let n = SIZES[0]; let at = [200.0, 300.0, 288.0, 384.0];
    let run = |mirror: bool, weight: f32| { let mut l = off(); l.mirror = mirror; let mut s = Studio::new(g.clone(), Input::Rgba, (1920, 1080), (3840, 2160)); for _ in 0..2 { s.picture(&gray, &l, None, None, 0.03).unwrap(); }
        // The part arrives at the model untouched, and comes back white in the upper half and black in the lower.
        s.path.crop(at, n, |v| { assert_eq!(v.len(), (n.0 * n.1 * 3) as usize); assert!(v.iter().all(|x| (x.to_f32() - 110.0 / 255.0).abs() < 0.02)); }).unwrap();
        let plane = (n.0 * n.1 * 4) as usize; let back: Vec<Half> = (0..plane * 3).map(|i| Half::from_f32((i % plane < plane / 2) as u8 as f32)).collect(); s.path.set_face(at, n, &back, weight); s.path.finish(&s.brain.params(&l, (3840, 2160), (1920, 1080), false, None)); let mut o = vec![]; s.path.export(false, Pixel::Nv12, 3840, 2160, &mut o).unwrap(); o };
    for mirror in [false, true] { let o = run(mirror, 1.0); let px = |x: usize, y: usize| o[y * 2 * 3840 + if mirror { 3839 - x * 2 } else { x * 2 }]; let bare = px(1200, 500); assert!(px(344, 430) > 215, "{}", px(344, 430)); assert!(px(344, 560) < 30); for (x, y) in [(195, 490), (495, 490), (344, 295), (344, 690), (202, 302)] { assert!(px(x, y).abs_diff(bare) < 4, "outside at {x} {y}: {} {bare}", px(x, y)); } }
    let o = run(false, 0.0); assert!(o[860 * 3840 + 688].abs_diff(o[1000 * 3840 + 2400]) < 4, "switched off it leaves no trace");
}
#[test]
fn only_4k_from_a_smaller_camera_gets_the_face_model() {
    let on = Look::default(); let mut no = Look::default(); no.face.on = false; let f = Studio::wants_face; let uhd = (3840, 2160); assert!(f(&on, (1920, 1080), uhd) && f(&on, (640, 480), uhd) && f(&on, (1080, 1920), uhd)); assert!(!f(&on, (1920, 1080), (1920, 1080)) && !f(&on, uhd, uhd) && !f(&no, (1920, 1080), uhd) && !f(&Look { strength: 0.0, ..Look::default() }, (1920, 1080), uhd));
}
#[test]
fn face_models_run_and_see_nobody_in_an_empty_room() {
    let mut f = match Face::load() { Ok(f) => f, Err(e) => { eprintln!("no graphics card here: {e}"); return } }; assert_eq!(f.find(&vec![-0.2; 512 * 288 * 3]).unwrap(), None);
    // A flat color must come back as the same color, or the face would change tint at its rim.
    for (i, (w, h)) in SIZES.iter().enumerate() { let one = (w * h) as usize; let x: Vec<Half> = [0.6, 0.4, 0.3].iter().flat_map(|c| vec![Half::from_f32(*c); one]).collect(); let mut o = vec![]; f.draw(i, &x, &mut o).unwrap(); assert_eq!(o.len(), one * 12); for (k, c) in [0.6, 0.4, 0.3].iter().enumerate() { let mean = o[k * one * 4..(k + 1) * one * 4].iter().map(|v| v.to_f32()).sum::<f32>() / (one * 4) as f32; assert!((mean - c).abs() < 0.02, "{w}x{h} plane {k}: {mean}"); } }
}
