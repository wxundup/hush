//! What a camera is really made of: read from the camera itself over USB, then matched with known models.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use windows::{Win32::{Devices::{DeviceAndDriverInstallation::*, Properties::DEVPROPTYPE, Usb::*}, Foundation::*, Storage::FileSystem::*, System::IO::DeviceIoControl}, core::{HSTRING, PCWSTR}};

/// One row of the table of known webcams.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known { pub vid: String, pub pid: String, pub name: String, pub sensor: Option<String>, pub megapixels: Option<f32>, pub aperture: Option<f32>, pub fov: Option<f32>, pub focus: Option<String>, pub best: Option<(u32, u32, f32)>, pub fastest: Option<(u32, u32, f32)>, pub usb: Option<String>, pub note: Option<String> }
pub fn known(vendor: u16, product: u16) -> Option<Known> { static ALL: std::sync::OnceLock<Vec<Known>> = std::sync::OnceLock::new(); let (v, p) = (format!("{vendor:04x}"), format!("{product:04x}")); ALL.get_or_init(|| serde_json::from_str(include_str!("../data/models.json")).expect("the table of webcams is part of the program")).iter().find(|k| k.vid == v && k.pid == p).cloned() }

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed { pub kind: String, pub w: u32, pub h: u32, pub fps: Vec<f32> }
/// What the camera says about itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub maker: Option<String>, pub product: Option<String>, pub serial: bool, pub firmware: String,
    /// "1.1", "2.0" or "3.0": the speed it runs at now, and whether it could go faster in another port.
    pub usb: String, pub faster: bool, pub milliamps: u32, pub uvc: String,
    /// Most the camera can put on the cable, in megabytes a second.
    pub lane: Option<f32>, pub sizes: Vec<Listed>, pub controls: Vec<&'static str>, /// Private maker functions found on the camera.
    pub extras: u32,
}

struct Hub(HANDLE);
impl Drop for Hub { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }
fn parent(d: u32) -> Option<u32> { let mut p = 0; (unsafe { CM_Get_Parent(&mut p, d, 0) } == CR_SUCCESS).then_some(p) }
fn id_of(d: u32) -> String { let mut b = [0u16; 400]; if unsafe { CM_Get_Device_IDW(d, &mut b, 0) } != CR_SUCCESS { return String::new(); } String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]) }

impl Hub {
    fn ask(&self, code: u32, b: &mut [u8]) -> Option<usize> { let mut got = 0; let p = b.as_mut_ptr(); unsafe { DeviceIoControl(self.0, code, Some(p as _), b.len() as u32, Some(p as _), b.len() as u32, Some(&mut got), None).ok()?; } Some(got as usize) }
    fn descriptor(&self, port: u32, value: u16, lang: u16, len: u16) -> Option<Vec<u8>> {
        let mut b = vec![0u8; 12 + len as usize]; b[..4].copy_from_slice(&port.to_le_bytes()); b[4] = 0x80; b[5] = 6; b[6..8].copy_from_slice(&value.to_le_bytes()); b[8..10].copy_from_slice(&lang.to_le_bytes()); b[10..12].copy_from_slice(&len.to_le_bytes());
        let n = self.ask(IOCTL_USB_GET_DESCRIPTOR_FROM_NODE_CONNECTION, &mut b)?; b.truncate(n); (n > 14).then(|| b.split_off(12))
    }
    fn words(&self, port: u32, i: u8) -> Option<String> { if i == 0 { return None; } let d = self.descriptor(port, 0x300 | i as u16, 0x409, 255)?; let n = (d[0] as usize).min(d.len()); let s = String::from_utf16_lossy(&d[2..n].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()); let s = s.trim().to_string(); (!s.is_empty()).then_some(s) }
}

/// Reads the camera behind a Windows camera id. Needs no special rights.
pub fn read(link: &str) -> Result<Sheet> {
    let l = link.trim_start_matches(r"\\?\"); let end = l.find("#{").context("not a USB camera")?; let instance = l[..end].replace('#', r"\"); if !instance.to_ascii_lowercase().starts_with(r"usb\") { bail!("This camera is not connected over USB."); }
    let mut d = 0; if unsafe { CM_Locate_DevNodeW(&mut d, &HSTRING::from(instance.as_str()), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS { bail!("The camera was unplugged."); }
    // The picture part of a camera with a microphone hangs one level below the camera itself.
    if instance.to_ascii_lowercase().contains("&mi_") { d = parent(d).context("no parent")?; }
    let (mut port, mut kind, mut n) = (0u32, DEVPROPTYPE(0), 4u32); if unsafe { CM_Get_DevNode_PropertyW(d, &windows::Win32::Devices::Properties::DEVPKEY_Device_Address, &mut kind, Some(&raw mut port as *mut u8), &mut n, 0) } != CR_SUCCESS { bail!("no port number"); }
    let hub = id_of(parent(d).context("no hub")?); let mut b = [0u16; 1000]; if unsafe { CM_Get_Device_Interface_ListW(&GUID_DEVINTERFACE_USB_HUB, &HSTRING::from(hub.as_str()), &mut b, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) } != CR_SUCCESS || b[0] == 0 { bail!("no hub"); }
    let hub = Hub(unsafe { CreateFileW(PCWSTR(b.as_ptr()), GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.context("the USB hub did not answer")?);

    let mut info = vec![0u8; 35 + 11 * 30]; info[..4].copy_from_slice(&port.to_le_bytes()); hub.ask(IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX, &mut info).context("the USB hub did not answer")?;
    let dev = &info[4..22]; let speed = info[23]; let release = u16::from_le_bytes([dev[12], dev[13]]);
    let mut v2 = [0u8; 16]; v2[..4].copy_from_slice(&port.to_le_bytes()); v2[4] = 16; v2[8] = 7; let flags = hub.ask(IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX_V2, &mut v2).map_or(0, |_| v2[12]);
    let head = hub.descriptor(port, 0x200, 0, 9).context("the camera did not describe itself")?; let total = u16::from_le_bytes([head[2], head[3]]); let c = hub.descriptor(port, 0x200, 0, total).context("the camera did not describe itself")?;
    let super_now = flags & 1 != 0 || speed >= 3;
    let mut s = parse(&c); s.maker = hub.words(port, dev[14]); s.product = hub.words(port, dev[15]); s.serial = dev[16] != 0; s.firmware = format!("{}.{:02x}", release >> 8, release & 0xFF);
    s.usb = if super_now { "3.0" } else if speed == 2 { "2.0" } else { "1.1" }.into(); s.faster = flags & 2 != 0 && !super_now; s.milliamps = c[8] as u32 * if super_now { 8 } else { 2 }; Ok(s)
}

/// Walks the descriptor blocks every USB camera has to carry.
fn parse(c: &[u8]) -> Sheet {
    let mut s = Sheet::default(); let (mut i, mut class, mut video) = (0, (0u8, 0u8), String::new()); let word = |d: &[u8], at: usize| u16::from_le_bytes([d[at], d[at + 1]]);
    while i + 2 <= c.len() {
        let n = c[i] as usize; if n < 2 || i + n > c.len() { break; } let d = &c[i..i + n]; i += n;
        match (d[1], class) {
            (4, _) if n >= 9 => class = (d[5], d[6]),
            // Most bytes in one slice of 125 microseconds, times how many go in each slice.
            (5, (14, 2)) if n >= 7 => { let m = word(d, 4); let rate = if d[3] & 3 == 1 { (m & 0x7FF) as f32 * (1 + (m >> 11 & 3)) as f32 * 8000.0 / 1e6 } else { 0.0 }; if rate > s.lane.unwrap_or(0.0) { s.lane = Some(rate); } }
            (0x24, (14, 1)) if n >= 3 => match d[2] {
                1 if n >= 5 => { let v = word(d, 3); s.uvc = format!("{}.{:x}", v >> 8, v >> 4 & 15); }
                2 if n >= 15 && word(d, 4) == 0x0201 => name(&mut s.controls, &d[15..(15 + d[14] as usize).min(n)], &[(1, "exposure mode"), (2, "constant frame rate"), (3, "exposure"), (5, "focus"), (7, "iris"), (9, "zoom"), (11, "pan and tilt"), (13, "roll"), (17, "auto focus")]),
                5 if n >= 8 => name(&mut s.controls, &d[8..(8 + d[7] as usize).min(n)], &[(0, "brightness"), (1, "contrast"), (2, "hue"), (3, "saturation"), (4, "sharpness"), (5, "gamma"), (6, "white balance"), (8, "backlight compensation"), (9, "gain"), (10, "lamp flicker"), (12, "auto white balance")]),
                6 => s.extras += 1, _ => {} },
            (0x24, (14, 2)) if n >= 3 => match d[2] {
                4 if n >= 9 => video = String::from_utf8_lossy(&d[5..9]).trim().to_string(), 6 => video = "MJPG".into(), 16 if n >= 9 => video = String::from_utf8_lossy(&d[5..9]).trim().to_string(), 19 | 21 => video = "H264".into(),
                5 | 7 | 17 if n >= 26 => { let at = if d[2] == 17 { 21 } else { 25 }; let from = 26; let fps = if d[at] == 0 { let v = |k: usize| u32::from_le_bytes(d[k..k + 4].try_into().unwrap()); if n >= 34 { vec![1e7 / v(30).max(1) as f32, 1e7 / v(26).max(1) as f32] } else { vec![] } } else { d[from..].chunks_exact(4).take(d[at] as usize).map(|b| 1e7 / u32::from_le_bytes(b.try_into().unwrap()).max(1) as f32).collect() };
                    let m = Listed { kind: video.clone(), w: word(d, 5) as u32, h: word(d, 7) as u32, fps }; if !s.sizes.contains(&m) { s.sizes.push(m); } }
                _ => {} },
            _ => {}
        }
    }
    s
}
fn name(out: &mut Vec<&'static str>, bits: &[u8], names: &[(usize, &'static str)]) { for (b, n) in names { if bits.get(b / 8).is_some_and(|v| v >> (b % 8) & 1 != 0) && !out.contains(n) { out.push(n); } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_loads_and_finds_models() { let k = known(0x046d, 0x085c).unwrap(); assert_eq!(k.name, "Logitech C922 Pro Stream"); assert!(known(1, 1).is_none()); }
    #[test]
    fn reads_hushs_own_description() {
        use crate::usbcam::*; let m = Model { name: "T".into(), maker: "T".into(), serial: "1".into(), vendor: 1, product: 1, bus_id: "1-2", lenient: false, knobs: vec![Knob { unit: 1, selector: 4, bit: 3, len: 4, min: 1, max: 10, step: 1, def: 1, cur: 1 }], formats: vec![Format { pixel: Pixel::Mjpg, sizes: vec![Size::new(1280, 720, &[30, 15])] }, Format { pixel: Pixel::Yuy2, sizes: vec![Size::new(640, 480, &[30])] }] };
        let s = parse(&configuration(&m)); assert_eq!(s.sizes.len(), 2); assert_eq!((s.sizes[0].kind.as_str(), s.sizes[0].w, s.sizes[1].kind.as_str()), ("MJPG", 1280, "YUY2")); assert!((s.sizes[0].fps[1] - 15.0).abs() < 0.01); assert_eq!(s.controls, ["exposure"]); assert_eq!(s.uvc, "1.1");
    }
    #[test]
    fn broken_descriptions_do_not_crash() { let mut seed = 7u32; for n in 0..3000 { let v: Vec<u8> = (0..n % 300).map(|_| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 24) as u8 % if n % 2 == 0 { 40 } else { 255 } }).collect(); parse(&v); } }
}
