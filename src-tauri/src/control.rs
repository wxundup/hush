//! One place for everything that can be triggered from outside the window, and the line the Stream Deck plugin uses.
use crate::{App, sync_tray};
use anyhow::Result;
use hush_engine::settings::{Sound, factory_presets};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::atomic::Ordering::Relaxed, time::Duration};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{io::{AsyncBufReadExt, AsyncWriteExt, BufReader}, net::windows::named_pipe::{NamedPipeServer, ServerOptions}};

pub const PLUGIN: &str = "resources/app.hush.mic.streamDeckPlugin";

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Deck { NoApp, Ready, Connected }
pub fn deck(connected: u32) -> Deck {
    use std::sync::OnceLock; static APP: OnceLock<bool> = OnceLock::new();
    if connected > 0 { return Deck::Connected; }
    let has = || { use windows::{Win32::System::Registry::*, core::w}; let mut k = HKEY::default(); unsafe { let ok = RegOpenKeyExW(HKEY_CLASSES_ROOT, w!(".streamDeckPlugin"), None, KEY_READ, &mut k).is_ok(); if ok { let _ = RegCloseKey(k); } ok } };
    if *APP.get_or_init(has) { Deck::Ready } else { Deck::NoApp }
}

pub fn say(app: &AppHandle, text: &str) { let _ = app.emit("say", text); }

pub fn act(app: &AppHandle, name: &str, id: &str) -> Result<(), String> {
    let s = app.state::<App>(); let e = |e: anyhow::Error| e.to_string();
    if crate::camera::act(app, name, id)? { return Ok(()); }
    match name {
        "mute" => { s.set_mute(!s.engine.is_muted()); sync_tray(app); }
        "clean" => { s.engine.set_on(!s.engine.is_on()); sync_tray(app); }
        "voice" => { let mut v = s.engine.sound(); v.voice.on = !v.voice.on; change(app, v); }
        "talk" => s.talk_button.store(id == "down", Relaxed),
        "sound" => { let g = s.sounds.lock().iter().find(|c| c.id == id).map(|c| c.gain).ok_or("That sound is no longer in Hush.")?; if !s.engine.status().running { return Err("Sounds need a working microphone to travel through. Pick one first.".into()); } s.engine.board().play(id, g); }
        "stopSounds" => s.engine.board().stop(None),
        "replay" => { let p = new_file(app, "Last 30 seconds", |p| s.engine.board().save_last(p)).map_err(e)?; say(app, &format!("Saved {}.", short(&p))); }
        "record" => match s.engine.board().stop_file() {
            Some(r) => say(app, &format!("Saved {}.", short(&r.map_err(e)?))),
            None => { new_file(app, "Recording", |p| s.engine.board().start_file(p.into())).map_err(e)?; }
        },
        "preset" => {
            let mine = s.presets.lock().iter().find(|p| p.id == id).map(|p| p.sound.clone());
            let now = s.engine.sound();
            let v = mine.or_else(|| factory_presets().into_iter().find(|p| p.id == id).map(|p| Sound { voice: now.voice.clone(), in_tune: now.in_tune.clone(), effect: now.effect.clone(), ..p.sound })).ok_or("That preset is no longer in Hush.")?;
            s.prefs.lock().preset = id.into(); change(app, v);
        }
        _ => return Err(format!("Hush does not know how to {name}.")),
    }
    Ok(())
}
fn change(app: &AppHandle, v: Sound) { let s = app.state::<App>(); s.engine.set_sound(v); let _ = app.emit("changed", (s.engine.sound(), s.prefs.lock().clone())); }
fn short(p: &std::path::Path) -> String { p.file_name().unwrap_or_default().to_string_lossy().into_owned() }

pub fn recordings(app: &AppHandle) -> Result<PathBuf> {
    let d = match std::env::var_os("HUSH_DATA") { Some(d) => PathBuf::from(d).join("recordings"), None => app.path().audio_dir()?.join("Hush") };
    std::fs::create_dir_all(&d)?; Ok(d)
}
fn new_file(app: &AppHandle, what: &str, save: impl Fn(&std::path::Path) -> Result<()>) -> Result<PathBuf> {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let name = format!("{what} {:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond); let dir = recordings(app)?;
    // Two in the same second get a number instead of replacing each other.
    let mut n = 1;
    loop {
        let p = dir.join(if n == 1 { format!("{name}.wav") } else { format!("{name} ({n}).wav") });
        match save(&p) {
            Ok(()) => return Ok(p),
            Err(e) if n < 100 && e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists) => n += 1,
            Err(e) => return Err(e),
        }
    }
}
/// A full or slow disk ends a recording early. Say so instead of counting on.
pub fn check_recording(app: &AppHandle) {
    let b = app.state::<App>(); let b = b.engine.board();
    if b.file_failed() && let Some(Err(e)) = b.stop_file() { say(app, &e.to_string()); }
}

#[derive(Deserialize)]
struct Ask { act: String, #[serde(default)] id: String }

/// A named pipe: unlike a network port, web pages and other computers cannot reach it.
pub fn serve(app: AppHandle, test_copy: bool) {
    let name = if test_copy { r"\\.\pipe\hush-control-test" } else { r"\\.\pipe\hush-control" };
    tauri::async_runtime::spawn(async move {
        let make = |first| ServerOptions::new().first_pipe_instance(first).reject_remote_clients(true).create(name);
        let mut next = match make(true) { Ok(p) => p, Err(e) => { log::warn!("Stream Deck line: {e}"); return; } };
        loop {
            if next.connect().await.is_err() { tokio::time::sleep(Duration::from_millis(500)).await; }
            let fresh = loop { match make(false) { Ok(p) => break p, Err(_) => tokio::time::sleep(Duration::from_secs(1)).await } };
            let pipe = std::mem::replace(&mut next, fresh); let a = app.clone();
            tauri::async_runtime::spawn(async move {
                let s = a.state::<App>(); s.decks.fetch_add(1, Relaxed);
                let _ = talk(&a, pipe).await;
                // A button that was held when the plugin vanished must not hold the mic forever.
                if s.decks.fetch_sub(1, Relaxed) == 1 { s.talk_button.store(false, Relaxed); }
            });
        }
    });
}

async fn talk(app: &AppHandle, pipe: NamedPipeServer) -> std::io::Result<()> {
    let (rd, mut wr) = tokio::io::split(pipe); let mut lines = BufReader::new(rd).lines(); let mut last = String::new();
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { return Ok(()) };
                let r = match serde_json::from_str::<Ask>(&line) { Ok(q) => act(app, &q.act, &q.id).map(|_| q.act == "replay"), Err(e) => Err(e.to_string()) };
                let answer = match r { Err(e) => { say(app, &e); serde_json::json!({ "error": e }) } Ok(true) => serde_json::json!({ "done": true }), Ok(false) => continue };
                wr.write_all(format!("{answer}\n").as_bytes()).await?;
            }
            _ = tick.tick() => { let now = state(app); if now != last { wr.write_all(now.as_bytes()).await?; wr.write_all(b"\n").await?; last = now; } }
        }
    }
}
/// What the buttons show. Sent again only when something in it changes.
pub fn state(app: &AppHandle) -> String {
    let s = app.state::<App>(); let p = s.prefs.lock().clone(); let b = s.engine.board();
    let playing: Vec<String> = b.playing().into_iter().map(|p| p.0).collect();
    let id = |i: &str, n: &str| serde_json::json!({ "id": i, "name": n });
    let mut v = serde_json::json!({
        "clean": s.engine.is_on(), "mute": s.engine.is_muted(), "voice": s.engine.sound().voice.on, "held": s.engine.is_held(), "talk": p.talk, "recording": b.recorded().is_some(), "preset": p.preset,
        "presets": factory_presets().iter().map(|p| id(p.id, p.name)).chain(s.presets.lock().iter().map(|p| id(&p.id, &p.name))).collect::<Vec<_>>(),
        "sounds": s.sounds.lock().iter().map(|c| id(&c.id, &c.name)).collect::<Vec<_>>(), "playing": playing,
    });
    if let (Some(v), serde_json::Value::Object(c)) = (v.as_object_mut(), crate::camera::deck(&s)) { v.extend(c); } v.to_string()
}
