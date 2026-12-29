//! Serves the software microphone with a 997 Hz tone, for testing against a real USB host.
use hush_engine::usbmic::UsbMic;
fn main() {
    let (mut tx, rx) = rtrb::RingBuffer::new(48_000);
    let m = UsbMic::start(rx, std::sync::Arc::new(960.into()), 47_899).unwrap();
    println!("port {}", m.port);
    let (mut t, begin) = (0u64, std::time::Instant::now());
    let end: u64 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(60);
    while begin.elapsed().as_secs() < end {
        while t < begin.elapsed().as_millis() as u64 * 48 { let _ = tx.push((t as f64 * 997.0 / 48_000.0 * std::f64::consts::TAU).sin() as f32 * 0.5); t += 1; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    println!("gaps {}", m.gaps.load(std::sync::atomic::Ordering::Relaxed));
}
