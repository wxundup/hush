//! Motion JPEG, which most webcams send. Decoded to the camera's own three planes, so nothing is resampled.
use anyhow::{Result, bail};
use std::borrow::Cow;
use zune_core::bytestream::ZCursor;
use zune_jpeg::JpegDecoder;

/// Fills `out` with brightness, then both color planes. Returns the size of a color plane.
pub fn decode(d: &[u8], w: u32, h: u32, out: &mut Vec<u8>) -> Result<(u32, u32)> {
    let d = with_tables(d); let mut j = JpegDecoder::new(ZCursor::new(&d[..])); j.decode_headers()?; let mut raw = j.raw_output();
    let (Some(l), Some(n)) = (raw.layout(), raw.num_components()) else { bail!("unreadable picture") };
    if (l[0].width, l[0].height) != (w as usize, h as usize) { bail!("The camera sent a different size than it promised."); }
    if n == 1 { out.clear(); out.resize((w * h) as usize, 0); raw.decode_into_planes_strided(&mut [&mut out[..]], &[l[0].width])?; out.extend([128u8; 2]); return Ok((1, 1)); }
    if n != 3 || (l[1].width, l[1].height) != (l[2].width, l[2].height) { bail!("unusual picture layout"); }
    let c = l[1].width * l[1].height; out.resize(l[0].width * l[0].height + 2 * c, 0); let (y, rest) = out.split_at_mut(l[0].width * l[0].height); let (u, v) = rest.split_at_mut(c);
    raw.decode_into_planes_strided(&mut [y, u, v], &[l[0].width, l[1].width, l[2].width])?; Ok((l[1].width as u32, l[1].height as u32))
}

/// Many webcams leave out the decoding tables because every one of them uses the same. Puts them back.
fn with_tables(d: &[u8]) -> Cow<'_, [u8]> {
    let mut i = 2; while i + 4 <= d.len() && d[i] == 0xFF { match d[i + 1] { 0xC4 => return Cow::Borrowed(d), 0xDA => break, _ => i += 2 + u16::from_be_bytes([d[i + 2], d[i + 3]]) as usize } }
    if d.len() < 4 { return Cow::Borrowed(d); } let mut v = Vec::with_capacity(d.len() + 420); v.extend(&d[..2]); v.extend(tables()); v.extend(&d[2..]); Cow::Owned(v)
}
/// The standard tables, from annex K of the JPEG standard.
pub fn tables() -> Vec<u8> {
    const DC: [[u8; 16]; 2] = [[0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0]];
    const AC: [[u8; 16]; 2] = [[0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7D], [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77]];
    const HEAD: [&[u8]; 2] = [&[1, 2, 3, 0, 4, 0x11, 5, 0x12, 0x21, 0x31, 0x41, 6, 0x13, 0x51, 0x61, 7, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 8, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82, 9, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A], &[0, 1, 2, 3, 0x11, 4, 5, 0x21, 0x31, 6, 0x12, 0x41, 0x51, 7, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 8, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 9, 0x23, 0x33, 0x52, 0xF0, 0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26, 0x27, 0x28, 0x29, 0x2A]];
    let mut v = vec![0xFF, 0xC4, 0, 0];
    for (i, dc) in DC.iter().enumerate() { v.push(i as u8); v.extend(dc); v.extend(0..12u8); }
    // The rest of each list simply counts up in rows of ten.
    for i in 0..2 { v.push(0x10 | i as u8); v.extend(AC[i]); let mut s = HEAD[i].to_vec(); for hi in 3..16u8 { for lo in 1..=10u8 { let x = hi << 4 | lo; if lo <= 10 && !s.contains(&x) { s.push(x); } } } s.truncate(162); v.extend(s); }
    let n = (v.len() - 2) as u16; v[2..4].copy_from_slice(&n.to_be_bytes()); v
}

#[cfg(test)]
mod tests {
    use super::*;
    use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
    fn make(s: SamplingFactor) -> Vec<u8> { let rgb: Vec<u8> = (0..64 * 48).flat_map(|i| [(i % 64 * 4) as u8, (i / 64 * 5) as u8, 90]).collect(); let mut v = vec![]; let mut e = Encoder::new(&mut v, 92); e.set_sampling_factor(s); e.encode(&rgb, 64, 48, ColorType::Rgb).unwrap(); v }
    /// The way most webcams send it: without the tables.
    fn strip(j: &[u8]) -> Vec<u8> { let mut o = j[..2].to_vec(); let mut i = 2; while j[i + 1] != 0xDA { let n = 2 + u16::from_be_bytes([j[i + 2], j[i + 3]]) as usize; if j[i + 1] != 0xC4 { o.extend(&j[i..i + n]); } i += n; } o.extend(&j[i..]); o }
    #[test]
    fn missing_tables_decode_the_same() {
        for (s, c) in [(SamplingFactor::F_2_1, (32, 48)), (SamplingFactor::F_2_2, (32, 24))] { let j = make(s); let (mut a, mut b) = (vec![], vec![]); assert_eq!(decode(&j, 64, 48, &mut a).unwrap(), c); let bare = strip(&j); assert!(bare.len() + 300 < j.len()); assert_eq!(decode(&bare, 64, 48, &mut b).unwrap(), c); assert!(a == b); }
    }
    #[test]
    fn damaged_pictures_are_errors_not_crashes() {
        let j = make(SamplingFactor::F_2_1); let mut o = vec![]; assert!(decode(&j, 32, 48, &mut o).is_err()); assert!(decode(&[], 64, 48, &mut o).is_err());
        for n in 0..j.len() { let _ = decode(&j[..n], 64, 48, &mut o); let mut x = j.clone(); x[n] ^= 0x55; let _ = decode(&x, 64, 48, &mut o); }
    }
}
