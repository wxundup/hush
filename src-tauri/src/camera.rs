//! The camera side of the app: what the Camera page shows and changes, and keeping the Hush camera plugged in.
use crate::{App, S, driver, store::UserLook, sync_tray};
use hush_camera::{live::{Cameras, Live, Rig, Setup, Status, Watch}, look::{Look, presets}, tools::Tool};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, ipc::{Channel, Response}};

#[derive(Clone, Serialize)]
pub struct LookInfo { id: String, name: String, about: String, look: Look, mine: bool }
/// Everything on the Camera page except the look, which the window keeps itself while you drag.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View { status: Status, cameras: Cameras, on: bool, improve: bool, camera: String, key: String, rig: Rig, tools: Vec<Tool>, port_error: Option<String> }
#[derive(Clone, Serialize)]
pub struct Start { view: View, look: Look, preset: String, defaults: Look, looks: Vec<LookInfo> }

pub fn view(s: &App) -> View {
    let c: Setup = s.camera.setup(); let cameras = s.camera.cameras(); let key = cameras.chosen.as_ref().map(|c| c.key()).unwrap_or(c.key.clone());
    View { rig: c.rigs.get(&key).cloned().unwrap_or_default(), status: s.camera.status(), tools: s.camera.tools(), cameras, on: c.on, improve: c.improve, camera: c.camera, key, port_error: s.camera_error.lock().clone() }
}
pub fn looks(s: &App) -> Vec<LookInfo> { presets().into_iter().map(|p| LookInfo { id: p.id.into(), name: p.name.into(), about: p.about.into(), look: p.look, mine: false }).chain(s.looks.lock().iter().map(|l| LookInfo { id: l.id.clone(), name: l.name.clone(), about: String::new(), look: l.look.clone(), mine: true })).collect() }
pub fn start(s: &App) -> Start { let c = s.camera.setup(); Start { view: view(s), look: c.look, preset: c.preset, defaults: Look::default(), looks: looks(s) } }

/// Pictures for the window arrive here as JPEG. They stay on this PC.
pub fn open(app: &AppHandle, setup: Setup) -> Live { let a = app.clone(); Live::start(setup, std::sync::Arc::new(move |j| if let Some(s) = a.try_state::<App>() && let Some(p) = &*s.camera_pipe.lock() { let _ = p.send(Response::new(j)); }), std::env::var_os("HUSH_DATA").is_some()) }

#[tauri::command] pub fn camera_pipe(s: S, pictures: Channel<Response>) { *s.camera_pipe.lock() = Some(pictures); }
#[tauri::command] pub fn camera_watch(s: S, size: Option<(u32, u32)>, wipe: f32) { s.camera.watch(size.map(|(w, h)| Watch { w, h, wipe })); }
#[tauri::command] pub fn set_look(s: S, look: Look, preset: String) { s.camera.change(|c| { c.look = look; c.preset = preset; }); }

#[derive(Deserialize)]
pub struct Change { on: Option<bool>, improve: Option<bool>, camera: Option<String>, rig: Option<(String, Rig)> }
#[tauri::command]
pub fn set_camera(app: AppHandle, s: S, change: Change) -> View {
    let found = change.camera.as_ref().and_then(|id| s.camera.cameras().list.into_iter().find(|f| f.id == *id));
    s.camera.change(|c| {
        if let Some(v) = change.on { c.on = v; } if let Some(v) = change.improve { c.improve = v; }
        if let Some(id) = change.camera { c.key = found.map(|f| f.key()).unwrap_or_default(); c.camera = id; } if let Some((k, r)) = change.rig { c.rigs.insert(k, r); }
    });
    if change.on.is_some() { plug_in(&s, 0); } sync_tray(&app); view(&s)
}
#[tauri::command] pub fn camera_test(s: S, on: bool) { s.camera.test(on); }
#[tauri::command]
pub fn save_look(s: S, name: String, look: Look) -> Result<Vec<LookInfo>, String> {
    let name = name.trim().chars().take(40).collect::<String>(); if name.is_empty() { return Err("Give the preset a name.".into()); } let id = format!("my-{}", name.to_lowercase()); let look = look.sanitized();
    { let mut l = s.looks.lock(); match l.iter_mut().find(|l| l.id == id) { Some(old) => old.look = look, None => l.push(UserLook { id: id.clone(), name, look }) } }
    s.camera.change(|c| c.preset = id); Ok(looks(&s))
}
#[tauri::command] pub fn delete_look(s: S, id: String) -> Vec<LookInfo> { s.looks.lock().retain(|l| l.id != id); looks(&s) }

/// Buttons and shortcuts. Returns false for a command that is not about the camera.
pub fn act(app: &AppHandle, name: &str, id: &str) -> Result<bool, String> {
    let s = app.state::<App>();
    match name {
        "cover" => { s.camera.cover(!s.camera.covered()); sync_tray(app); }
        "look" => s.camera.change(|c| c.improve = !c.improve),
        "blur" => { s.camera.change(|c| c.look.blur.on = !c.look.blur.on); tell(app); }
        "lookPreset" => { let l = looks(&s).into_iter().find(|l| l.id == id).ok_or("That camera preset is no longer in Hush.")?; s.camera.change(|c| { c.look = l.look; c.preset = l.id; }); tell(app); }
        _ => return Ok(false),
    }
    let _ = app.emit("camera", view(&s)); Ok(true)
}
pub fn tell(app: &AppHandle) { let c = app.state::<App>().camera.setup(); let _ = app.emit("look", (c.look, c.preset)); }

/// Keeps the Hush camera connected while it is switched on. Called once a second.
pub fn plug_in(s: &App, tick: u32) {
    let on = s.camera.setup().on; if !on || !driver::installed() || matches!(*s.driver.lock(), driver::State::Installing | driver::State::Restart) { if s.camera.port().is_some() { s.camera.unplug(); } *s.camera_error.lock() = None; return; }
    if s.camera.attached() { *s.camera_error.lock() = None; return; }
    // Try at once, then every five seconds.
    if s.camera.port().is_none() || tick % 20 == 0 {
        let r = s.camera.plug().and_then(|p| driver::attach(p, s.camera.bus())); if let Err(e) = &r { log::warn!("attach camera: {e}"); }
        *s.camera_error.lock() = r.err().filter(|_| !s.camera.attached()).map(|e| format!("Windows did not accept the Hush camera: {e}"));
    }
}
/// For the Stream Deck: which buttons light up.
pub fn deck(s: &App) -> serde_json::Value { let c = s.camera.setup(); serde_json::json!({ "cover": s.camera.covered(), "look": c.improve, "blur": c.improve && c.look.blur.on, "lookPreset": c.preset, "looks": looks(s).iter().map(|l| serde_json::json!({ "id": l.id, "name": l.name })).collect::<Vec<_>>() }) }
