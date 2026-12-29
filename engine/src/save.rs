//! Writes finished sound to disk. MP3 and M4A use the encoders that come with Windows.
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use windows::{Win32::Media::MediaFoundation::*, core::{GUID, HSTRING, Interface}};

/// Asks `get` for the sound a second at a time. The file only takes its final name once it is complete.
pub fn save(path: &Path, len: usize, get: &mut dyn FnMut(usize, &mut [f32]) -> Result<()>) -> Result<()> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if !["wav", "mp3", "m4a"].contains(&ext.as_str()) { bail!("Hush can save as WAV, MP3 or M4A."); }
    let part = reserve(path, &ext)?;
    let r = match ext.as_str() {
        "wav" => wav(&part, len, get),
        "mp3" => windows_encoder(&part, &MFAudioFormat_MP3, len, get).context("Windows could not make an MP3. Save it as WAV instead"),
        _ => windows_encoder(&part, &MFAudioFormat_AAC, len, get).context("Windows could not make an M4A. Save it as WAV instead"),
    };
    let r = r.and_then(|_| Ok(std::fs::rename(&part, path)?));
    if r.is_err() { let _ = std::fs::remove_file(&part); }
    r
}

/// An empty file next to `path` under a name nobody uses, so writing to it cannot destroy anything.
fn reserve(path: &Path, ext: &str) -> Result<PathBuf> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    for n in 0..1000 {
        let p = path.with_file_name(format!("{name}.hush-{}-{n}.{ext}", std::process::id()));
        match std::fs::File::create_new(&p) { Ok(_) => return Ok(p), Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {} Err(e) => return Err(e.into()) }
    }
    bail!("Hush could not find a free name next to this file.")
}

fn blocks(len: usize, get: &mut dyn FnMut(usize, &mut [f32]) -> Result<()>, put: &mut dyn FnMut(usize, &[f32]) -> Result<()>) -> Result<()> {
    let mut b = vec![0f32; 48_000];
    for at in (0..len).step_by(b.len()) { let n = (len - at).min(48_000); get(at, &mut b[..n])?; put(at, &b[..n])?; }
    Ok(())
}
fn wav(path: &Path, len: usize, get: &mut dyn FnMut(usize, &mut [f32]) -> Result<()>) -> Result<()> {
    let mut w = hound::WavWriter::create(path, crate::board::SPEC)?;
    blocks(len, get, &mut |_, x| { for v in x { w.write_sample(crate::board::int24(*v))?; } Ok(()) })?;
    Ok(w.finalize()?)
}
fn windows_encoder(path: &Path, kind: &GUID, len: usize, get: &mut dyn FnMut(usize, &mut [f32]) -> Result<()>) -> Result<()> {
    crate::com();
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)?;
        let w = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, None)?;
        // 128 kbit/s for one channel, twice what podcasts use for a voice.
        // The encoder lists what it can make, with details this code would otherwise have to guess.
        let list = MFTranscodeGetAudioOutputAvailableTypes(kind, MFT_ENUM_FLAG_ALL.0 as u32, None)?; let mut best: Option<(u32, IMFMediaType)> = None;
        for k in 0..list.GetElementCount()? {
            let t: IMFMediaType = list.GetElement(k)?.cast()?; let v = |g: &GUID| t.GetUINT32(g).unwrap_or(0);
            if v(&MF_MT_AUDIO_SAMPLES_PER_SECOND) != 48_000 || v(&MF_MT_AUDIO_NUM_CHANNELS) != 1 || v(&MF_MT_AAC_PAYLOAD_TYPE) != 0 { continue; }
            let off = v(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND).abs_diff(16_000); if best.as_ref().is_none_or(|b| off < b.0) { best = Some((off, t)); }
        }
        let i = w.AddStream(&best.context("no 48 kHz mono format")?.1)?;
        let from = MFCreateMediaType()?; from.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?; from.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        for (k, v) in [(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000), (&MF_MT_AUDIO_NUM_CHANNELS, 1), (&MF_MT_AUDIO_BITS_PER_SAMPLE, 16), (&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2), (&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 96_000)] { from.SetUINT32(k, v)?; }
        w.SetInputMediaType(i, &from, None)?;
        w.BeginWriting()?;
        blocks(len, get, &mut |at, x| {
            let b = MFCreateMemoryBuffer(x.len() as u32 * 2)?; let mut p = std::ptr::null_mut(); b.Lock(&mut p, None, None)?;
            for (k, v) in x.iter().enumerate() { (p as *mut i16).add(k).write_unaligned((v.clamp(-1.0, 1.0) * 32767.0).round() as i16); }
            b.Unlock()?; b.SetCurrentLength(x.len() as u32 * 2)?;
            let s = MFCreateSample()?; s.AddBuffer(&b)?; s.SetSampleTime((at as i64 * 10_000_000) / 48_000)?; s.SetSampleDuration((x.len() as i64 * 10_000_000) / 48_000)?;
            Ok(w.WriteSample(i, &s)?)
        })?;
        w.Finalize()?;
    }
    Ok(())
}
