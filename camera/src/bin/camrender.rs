//! Runs a recorded webcam clip through the camera path, for looking at and measuring.
//! camrender in.mkv out.mkv WxH [settings.json] [--mid]
use hush_camera::{gpu::*, look::Look, seer::Seer, studio::Studio, usbcam::Pixel};
use std::{io::{Read, Write}, process::{Command, Stdio}};
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect(); let mid = a.iter().any(|x| x == "--mid"); let size = |s: &str| { let (w, h) = s.split_once('x').unwrap(); (w.parse::<u32>().unwrap(), h.parse::<u32>().unwrap()) };
    let probe = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v", "-show_entries", "stream=width,height", "-of", "csv=p=0:s=x", &a[1]]).output()?; let src = size(String::from_utf8(probe.stdout)?.trim().trim_end_matches('x')); let out = size(&a[3]);
    let look: Look = match a.get(4).filter(|x| !x.starts_with("--")) { Some(j) => serde_json::from_str::<Look>(&if j.starts_with('{') { j.clone() } else { std::fs::read_to_string(j)? })?.sanitized(), None => Look::default() };
    let t = std::time::Instant::now(); let g = Gpu::new()?; let t1 = t.elapsed(); let mut seer = Seer::load(true)?; eprintln!("{} | graphics ready {:?}, models {:?}, on gpu {} depth {}", g.name, t1, t.elapsed() - t1, seer.on_gpu, seer.has_depth());
    let mut st = Studio::new(g, Input::Rgba, src, out);
    let mut inp = Command::new("ffmpeg").args(["-v", "error", "-i", &a[1], "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).stdout(Stdio::piped()).spawn()?; let mut r = inp.stdout.take().unwrap();
    let mut enc = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "nv12", "-colorspace", "bt709", "-color_range", "tv", "-s", &a[3], "-r", if mid { "60" } else { "30" }, "-i", "-", "-c:v", "libx264", "-crf", "10", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", &a[2]]).stdin(Stdio::piped()).spawn()?; let mut w = enc.stdin.take().unwrap();
    let mut b = vec![0u8; (src.0 * src.1 * 4) as usize]; let mut o = vec![]; let (mut n, mut sum) = (0, [0f32; 3]);
    while r.read_exact(&mut b).is_ok() {
        let t = std::time::Instant::now(); st.picture(&b, &look, Some(&mut seer), 1.0 / 30.0)?; if mid && n > 0 { st.path.between(); st.path.export(true, Pixel::Nv12, out.0, out.1, &mut o)?; w.write_all(&o)?; }
        st.path.export(false, Pixel::Nv12, out.0, out.1, &mut o)?; if n > 5 { sum[0] += st.times.clean; sum[1] += st.times.see; sum[2] += t.elapsed().as_secs_f32() * 1000.0; } n += 1; w.write_all(&o)?;
    }
    drop(w); enc.wait()?; let k = (n - 6).max(1) as f32; eprintln!("{n} pictures, clean {:.1} ms, models {:.1} ms, all {:.1} ms | {:?} near {:.2}", sum[0] / k, sum[1] / k, sum[2] / k, st.brain.read, seer.near); Ok(())
}
