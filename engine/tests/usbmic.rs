//! Plays the part of the Windows driver: plugs the microphone in, waits, then starts recording.
use hush_engine::usbmic::{BUS_ID, UsbMic};
use std::{io::{Read, Write}, net::TcpStream, thread::sleep, time::Duration};

fn plug_in(port: u16) -> TcpStream {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut m = vec![1, 0x11, 0x80, 3, 0, 0, 0, 0]; let mut id = [0u8; 32]; id[..BUS_ID.len()].copy_from_slice(BUS_ID.as_bytes()); m.extend(id);
    s.write_all(&m).unwrap();
    let mut r = vec![0u8; 8 + 0x138]; s.read_exact(&mut r).unwrap();
    assert_eq!(r[7], 0, "refused"); s
}
/// Asks for `ms` milliseconds of sound and returns the samples.
fn record(s: &mut TcpStream, first: u32, ms: u32) -> Vec<f32> {
    let mut all = vec![];
    for seq in first..first + ms / 10 {
        let mut m = vec![];
        for v in [1, seq, 0x10001, 1, 1, 0, 1470, 0, 10, 1, 0, 0] { m.extend(u32::to_be_bytes(v)); }
        for i in 0..10u32 { for v in [i * 147, 147, 0, 0] { m.extend(v.to_be_bytes()); } }
        s.write_all(&m).unwrap();
        let mut h = [0u8; 48]; s.read_exact(&mut h).unwrap();
        let n = u32::from_be_bytes(h[24..28].try_into().unwrap()) as usize;
        let mut d = vec![0u8; n + 160]; s.read_exact(&mut d).unwrap();
        all.extend(d[..n].chunks_exact(3).map(|b| i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2_147_483_648.0));
    }
    all
}

#[test]
fn an_app_that_starts_recording_never_hears_what_was_said_before() {
    let (mut tx, rx) = rtrb::RingBuffer::new(48_000);
    let mic = UsbMic::start(rx, std::sync::Arc::new(960.into()), 0).unwrap();
    let old = |tx: &mut rtrb::Producer<f32>| while tx.push(0.9).is_ok() {};
    let fresh = |tx: &mut rtrb::Producer<f32>, n: usize| for _ in 0..n { let _ = tx.push(0.1); };
    old(&mut tx);
    let mut s = plug_in(mic.port);
    sleep(Duration::from_millis(300));
    fresh(&mut tx, 24_000);
    let a = record(&mut s, 1, 100);
    assert!(a.iter().all(|v| *v < 0.2) && a.iter().any(|v| *v > 0.09), "first start: {:?}", a.iter().cloned().fold(0.0, f32::max));
    // The app stops, you keep talking, another app starts.
    old(&mut tx); sleep(Duration::from_millis(300)); fresh(&mut tx, 24_000);
    let b = record(&mut s, 100, 100);
    assert!(b.iter().all(|v| *v < 0.2) && b.iter().any(|v| *v > 0.09), "second start: {:?}", b.iter().cloned().fold(0.0, f32::max));
}
