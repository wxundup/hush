#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod camera;
mod control;
mod driver;
mod keys;
mod store;
mod tools;
mod update;

use hush_engine::{board::Cue, clip, files::{Files, Info, Playing, Wave}, engine::{Check, Engine, Frame, Listen, Status}, io::{DeviceList, HUSH_MIC, Kind}, settings::*};
use parking_lot::Mutex;
use serde::Serialize;
use std::{path::PathBuf, sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}, time::Duration};
use store::{Clip, Prefs, Saved, Store, UserPreset};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent, image::Image, ipc::Channel as Pipe, menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem}, path::BaseDirectory, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}};
use tauri_plugin_autostart::ManagerExt;

struct App { camera: hush_camera::live::Live, camera_error: Mutex<Option<String>>, camera_pipe: Mutex<Option<Pipe<tauri::ipc::Response>>>, looks: Mutex<Vec<store::UserLook>>, files: Files, sounds: Mutex<Vec<Clip>>, dir: PathBuf, talk_button: AtomicBool, decks: AtomicU32, engine: Engine, prefs: Mutex<Prefs>, presets: Mutex<Vec<UserPreset>>, store: Mutex<Store>, pipe: Mutex<Option<Pipe<Tick>>>, driver: Mutex<driver::State>, driver_error: Mutex<Option<String>>, tray: Mutex<Option<[CheckMenuItem<tauri::Wry>; 3]>>, menu: Mutex<Option<Menu<tauri::Wry>>>, update: Mutex<update::State> }
type S<'a> = State<'a, App>;

#[derive(Serialize)]
struct PresetInfo { id: String, name: String, about: String, sound: Sound, mine: bool }
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Live { status: Status, devices: DeviceList, sound: Sound, on: bool, mute: bool, driver: driver::State, driver_error: Option<String>, sounds: Vec<SoundInfo>, deck: control::Deck }
#[derive(Clone, Serialize)]
struct SoundInfo { #[serde(flatten)] clip: Clip, ready: bool }
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Boot { live: Live, chosen: Devices, prefs: Prefs, presets: Vec<PresetInfo>, defaults: Sound, autostart: bool, version: String, files: Vec<Info>, update: update::View, camera: camera::Start }
/// What the window hears 30 times a second.
#[derive(Clone, Serialize)]
struct Tick { #[serde(flatten)] frame: Frame, files: Playing }

impl App {
    fn saved(&self) -> Saved { Saved { on: self.engine.is_on(), sound: self.engine.sound(), devices: self.engine.devices(), prefs: self.prefs.lock().clone(), presets: self.presets.lock().clone(), sounds: self.sounds.lock().clone(), voice: self.engine.voice().map(|v| v.to_vec()), camera: self.camera.setup(), looks: self.looks.lock().clone() } }
    fn live(&self) -> Live { Live { status: self.engine.status(), devices: self.engine.list(), sound: self.engine.sound(), on: self.engine.is_on(), mute: self.engine.is_muted(), driver: *self.driver.lock(), driver_error: self.driver_error.lock().clone(), sounds: self.sounds.lock().iter().map(|c| SoundInfo { ready: self.engine.board().has(&c.id), clip: c.clone() }).collect(), deck: control::deck(self.decks.load(Relaxed)) } }
    fn set_mute(&self, v: bool) {
        if v != self.engine.is_muted() && self.prefs.lock().cues { self.engine.board().cue(if v { Cue::Muted } else { Cue::Unmuted }); }
        self.engine.set_mute(v);
    }
    /// Everything in the preferences that the sound engine needs to know about.
    fn apply_prefs(&self, p: &Prefs) { self.engine.set_reminder(p.remind); self.camera.let_tools(p.tools); let b = self.engine.board(); b.hear.store(p.hear_sounds, Relaxed); b.set_volume(p.sound_volume); }
    fn all_presets(&self) -> Vec<PresetInfo> {
        factory_presets().into_iter().map(|p| PresetInfo { id: p.id.into(), name: p.name.into(), about: p.about.into(), sound: p.sound, mine: false })
            .chain(self.presets.lock().iter().map(|p| PresetInfo { id: p.id.clone(), name: p.name.clone(), about: String::new(), sound: p.sound.clone(), mine: true })).collect()
    }
}

#[tauri::command]
fn boot(app: AppHandle, s: S, frames: Pipe<Tick>) -> Boot {
    *s.pipe.lock() = Some(frames);
    Boot { live: s.live(), chosen: s.engine.devices(), prefs: s.prefs.lock().clone(), presets: s.all_presets(), defaults: Sound::default(), autostart: app.autolaunch().is_enabled().unwrap_or(false), version: app.package_info().version.to_string(), files: s.files.list(), update: s.update.lock().view.clone(), camera: camera::start(&s) }
}
#[tauri::command] fn set_sound(s: S, sound: Sound) { s.engine.set_sound(sound); }
#[tauri::command] fn set_devices(s: S, devices: Devices) { s.engine.set_devices(devices); }
#[tauri::command] fn set_on(app: AppHandle, s: S, on: bool) { s.engine.set_on(on); sync_tray(&app); }
#[tauri::command] fn set_mute(app: AppHandle, s: S, mute: bool) { s.set_mute(mute); sync_tray(&app); }
#[tauri::command] fn listen(s: S, mode: String) { s.files.set_playing(false); s.engine.set_listen(match mode.as_str() { "live" => Listen::Live, "take" => Listen::Take, _ => Listen::Off }); }
#[tauri::command] fn set_original(s: S, original: bool) { s.engine.set_original(original); }
#[tauri::command] fn record(s: S) { s.engine.record_take(); }
#[tauri::command] fn stop_record(s: S) -> f32 { s.engine.stop_take() }
#[tauri::command(async)] fn export_take(s: S, path: PathBuf) -> Result<(), String> { s.engine.export_take(&path).map_err(|e| e.to_string()) }
#[tauri::command] fn start_check(s: S) { s.engine.start_check(); }
#[tauri::command] fn cancel_check(s: S) { s.engine.cancel_check(); }
#[tauri::command] fn check(s: S) -> Check { s.engine.check() }
#[tauri::command] fn forget_voice(s: S) { s.engine.forget_voice(); }
#[tauri::command] fn reconnect(s: S) { s.engine.restart(); }

#[tauri::command] fn update_check(app: AppHandle) { tauri::async_runtime::spawn(update::check(app, true)); }
#[tauri::command] fn update_install(app: AppHandle) { tauri::async_runtime::spawn(update::install(app)); }

#[tauri::command] fn files_add(s: S, paths: Vec<PathBuf>) -> Option<String> { s.files.add(paths) }
#[tauri::command] fn file_choose(s: S, id: String) { s.files.choose(&id); }
#[tauri::command] fn file_remove(s: S, id: String) { s.files.remove(&id); }
#[tauri::command] fn file_sound(s: S, id: String, sound: Sound) { s.files.set_sound(&id, sound); }
#[tauri::command(async)] fn file_tune(s: S, id: String) -> Result<(), String> { s.files.tune(&id).map_err(|e| e.to_string()) }
#[tauri::command] fn file_play(s: S, on: bool) -> Result<(), String> { if on { if s.engine.ears().device().is_none() { return Err("Windows has no headphones or speakers to play on.".into()); } s.engine.set_listen(Listen::Off); } s.files.set_playing(on); Ok(()) }
#[tauri::command] fn file_seek(s: S, at: f32) { s.files.seek(at); }
#[tauri::command] fn file_original(s: S, on: bool) { s.files.set_original(on); }
#[tauri::command(async)] fn file_wave(s: S, id: String, n: usize) -> Option<Wave> { s.files.wave(&id, n) }
#[tauri::command(async)] fn file_save(s: S, id: String, path: PathBuf) -> Result<(), String> { s.files.save(&id, &path).map_err(|e| format!("{e:#}")) }
/// Puts "name (clean).wav" for every file into one folder.
#[tauri::command(async)] fn files_save(s: S, dir: PathBuf) -> (usize, Vec<String>) { s.files.save_all(&dir, "wav") }

#[tauri::command]
fn save_preset(s: S, name: String, sound: Sound) -> Result<Vec<PresetInfo>, String> {
    let name = name.trim().chars().take(40).collect::<String>();
    if name.is_empty() { return Err("Give the preset a name.".into()); }
    let mut p = s.presets.lock();
    let id = format!("my-{}", name.to_lowercase());
    match p.iter_mut().find(|p| p.id == id) { Some(old) => old.sound = sound.sanitized(), None => p.push(UserPreset { id: id.clone(), name, sound: sound.sanitized() }) }
    drop(p); s.prefs.lock().preset = id;
    Ok(s.all_presets())
}
#[tauri::command]
fn delete_preset(s: S, id: String) -> Vec<PresetInfo> { s.presets.lock().retain(|p| p.id != id); s.all_presets() }

#[tauri::command]
fn set_prefs(app: AppHandle, s: S, prefs: Prefs) -> Result<(), String> {
    let old = s.prefs.lock().clone(); let clips = s.sounds.lock().clone();
    if prefs.talk_key != old.talk_key && !keys::can_watch(&prefs.talk_key) { return Err("Hush cannot follow that key while you hold it. Pick another one.".into()); }
    if keys::list(&old, &clips) != keys::list(&prefs, &clips) && let Err(e) = keys::bind(&app, &prefs, &clips) { let _ = keys::bind(&app, &old, &clips); return Err(e); }
    if (&old.theme, &old.color) != (&prefs.theme, &prefs.color) { paint_frame(&app, &prefs); }
    s.apply_prefs(&prefs); *s.prefs.lock() = prefs;
    Ok(())
}

/// Copies sound files into Hush's folder and gets them ready to play. Returns one line for each file that would not go in.
#[tauri::command(async)]
fn add_sounds(app: AppHandle, s: S, paths: Vec<PathBuf>) -> Vec<String> {
    let mut wrong = vec![]; let dir = s.dir.join("sounds"); let _ = std::fs::create_dir_all(&dir);
    for p in paths {
        let name: String = p.file_stem().and_then(|n| n.to_str()).unwrap_or("Sound").chars().take(60).collect();
        let r = clip::load(&p).and_then(|data| {
            let id = format!("{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos());
            let file = format!("{id}.{}", p.extension().and_then(|e| e.to_str()).unwrap_or("snd"));
            std::fs::copy(&p, dir.join(&file))?;
            s.engine.board().set(&id, data);
            s.sounds.lock().push(Clip { id, name: name.clone(), file, ..Default::default() }); Ok(())
        });
        if let Err(e) = r { wrong.push(format!("{name}: {e}")); }
    }
    let _ = app.emit("live", s.live()); wrong
}
#[tauri::command]
fn set_sound_clip(app: AppHandle, s: S, id: String, name: String, gain: f32, key: String) -> Result<(), String> {
    let old = s.sounds.lock().clone(); let mut new = old.clone();
    let Some(c) = new.iter_mut().find(|c| c.id == id) else { return Ok(()) };
    let name: String = name.trim().chars().take(60).collect(); if !name.is_empty() { c.name = name; }
    c.gain = gain.clamp(-40.0, 12.0); c.key = key; s.engine.board().set_gain(&id, c.gain);
    let p = s.prefs.lock().clone();
    if keys::list(&p, &old) != keys::list(&p, &new) && let Err(e) = keys::bind(&app, &p, &new) { let _ = keys::bind(&app, &p, &old); return Err(e); }
    *s.sounds.lock() = new; let _ = app.emit("live", s.live()); Ok(())
}
#[tauri::command]
fn remove_sound(app: AppHandle, s: S, id: String) {
    let gone = { let mut l = s.sounds.lock(); l.iter().position(|c| c.id == id).map(|i| l.remove(i)) };
    s.engine.board().remove(&id);
    if let Some(c) = gone { let _ = std::fs::remove_file(s.dir.join("sounds").join(c.file)); let _ = keys::bind(&app, &s.prefs.lock().clone(), &s.sounds.lock().clone()); }
    let _ = app.emit("live", s.live());
}
/// Every command a shortcut, a Stream Deck button or the window can give.
#[tauri::command]
fn act(app: AppHandle, name: String, id: Option<String>) -> Result<(), String> { control::act(&app, &name, id.as_deref().unwrap_or("")) }
#[tauri::command]
fn open_recordings(app: AppHandle) -> Result<(), String> { let d = control::recordings(&app).map_err(|e| e.to_string())?; std::process::Command::new("explorer.exe").arg(d).spawn().map(|_| ()).map_err(|e| e.to_string()) }
/// Hands the plugin to the Stream Deck app, which asks before it installs anything.
#[tauri::command]
fn add_stream_deck(app: AppHandle) -> Result<(), String> {
    let f = app.path().resolve(control::PLUGIN, BaseDirectory::Resource).map_err(|e| e.to_string())?;
    if !f.exists() { return Err("The Stream Deck plugin is missing from this copy of Hush. Reinstall Hush to get it back.".into()); }
    std::process::Command::new("explorer.exe").arg(f).spawn().map(|_| ()).map_err(|e| e.to_string())
}
#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<(), String> { let a = app.autolaunch(); if on { a.enable() } else { a.disable() }.map_err(|e| e.to_string()) }

/// Installs the driver behind the Hush microphone. Windows shows its own permission prompt.
#[tauri::command]
fn install_driver(app: AppHandle, s: S, camera: bool) -> Result<(), String> {
    if *s.driver.lock() == driver::State::Installing { return Ok(()); }
    let setup = app.path().resolve(driver::FILE, BaseDirectory::Resource).map_err(|e| e.to_string())?;
    *s.driver.lock() = driver::State::Installing; *s.driver_error.lock() = None;
    std::thread::spawn(move || {
        let s = app.state::<App>();
        let r = driver::install(&setup);
        *s.driver.lock() = match r {
            Ok(true) => driver::State::Restart,
            Ok(false) => driver::State::Ready,
            Err(e) => { *s.driver_error.lock() = Some(e.to_string()); if driver::installed() { driver::State::Ready } else { driver::State::Missing } }
        };
        if driver::installed() && !camera { let mut d = s.engine.devices(); d.output = HUSH_MIC.into(); s.engine.set_devices(d.clone()); let _ = app.emit("devices", d); }
    });
    Ok(())
}
#[tauri::command]
fn open_windows(page: String) -> Result<(), String> {
    let uri = match page.as_str() { "sound" => "ms-settings:sound", "privacy" => "ms-settings:privacy-microphone", "camera" => "ms-settings:privacy-webcam", _ => return Err("unknown page".into()) };
    std::process::Command::new("explorer.exe").arg(uri).spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn sync_tray(app: &AppHandle) {
    let s = app.state::<App>();
    let (on, mute) = (s.engine.is_on(), s.engine.is_muted());
    if let Some([a, b, c]) = &*s.tray.lock() { let _ = a.set_checked(on); let _ = b.set_checked(mute); let _ = c.set_checked(s.camera.covered()); }
    if let Some(t) = app.tray_by_id("hush") {
        let img: &[u8] = if mute { include_bytes!("../icons/tray-muted.png") } else if on { include_bytes!("../icons/tray.png") } else { include_bytes!("../icons/tray-off.png") };
        if let Ok(i) = Image::from_bytes(img) { let _ = t.set_icon(Some(i)); }
        let _ = t.set_tooltip(Some(if mute { "Hush: muted" } else if on { "Hush: cleaning your mic" } else { "Hush: off, mic passes through" }));
    }
    let _ = app.emit("live", s.live());
}

/// Every way out ends here, so a recording is always closed properly.
fn finish(app: &AppHandle) { if let Some(s) = app.try_state::<App>() { let _ = s.engine.board().stop_file(); s.store.lock().write(&s.saved()); s.camera.close(); } }

fn show(app: &AppHandle) { if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.unminimize(); let _ = w.set_focus(); } }

/// The ground and text color of a theme, as 0xRRGGBB. The same colors as in app.css.
fn frame(color: &str, dark: bool) -> (u32, u32) {
    match (color, dark) {
        ("sage", true) => (0x92bc9a, 0x261322), ("sage", false) => (0xa9d1b8, 0x261322),
        ("sky", true) => (0x81b7d9, 0x2a140a), ("sky", false) => (0xa4cbec, 0x2a140a),
        ("rose", true) => (0xda9ca6, 0x032017), ("rose", false) => (0xecb6b8, 0x032017),
        ("graphite", true) => (0x141619, 0xedf0f4), ("graphite", false) => (0xd7d9dd, 0x0d1b2d),
        ("midnight", true) => (0x0b152b, 0xeef0f4), ("midnight", false) => (0xcfd9f2, 0x111a2d),
        (_, true) => (0xe49e67, 0x101a2d), (_, false) => (0xefba85, 0x101a2d),
    }
}
/// Makes the Windows title bar the same color as the app, so the window reads as one surface.
fn paint_frame(app: &AppHandle, prefs: &store::Prefs) {
    use windows::Win32::{Foundation::{COLORREF, HWND}, Graphics::Dwm::*};
    let Some(w) = app.get_webview_window("main") else { return };
    let _ = w.set_theme(match &*prefs.theme { "dark" => Some(tauri::Theme::Dark), "light" => Some(tauri::Theme::Light), _ => None });
    let dark = match &*prefs.theme { "dark" => true, "light" => false, _ => w.theme().map(|t| t == tauri::Theme::Dark).unwrap_or(true) };
    let (bg, fg) = frame(&prefs.color, dark);
    // Shows for a moment while the page loads.
    let _ = w.set_background_color(Some(tauri::window::Color((bg >> 16) as u8, (bg >> 8) as u8, bg as u8, 255)));
    let bgr = |c: u32| COLORREF((c & 0xff) << 16 | (c & 0xff00) | c >> 16);
    if let Ok(h) = w.hwnd() { unsafe { for (a, c) in [(DWMWA_CAPTION_COLOR, bg), (DWMWA_TEXT_COLOR, fg), (DWMWA_BORDER_COLOR, bg)] { let c = bgr(c); let _ = DwmSetWindowAttribute(HWND(h.0 as _), a, &c as *const _ as _, 4); } } }
}

fn main() {
    let hidden = std::env::args().any(|a| a == "--hidden");
    // A copy with its own settings folder is a test copy, and may run next to the real one.
    let own = std::env::var_os("HUSH_DATA").is_some();
    let mut app = tauri::Builder::default();
    if !own { app = app.plugin(tauri_plugin_single_instance::init(|app, _, _| show(app))); }
    app
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let dir = std::env::var_os("HUSH_DATA").map(PathBuf::from).unwrap_or(app.path().app_config_dir()?);
            std::fs::create_dir_all(&dir)?;
            if let Ok(f) = std::fs::File::create(dir.join("hush.log")) { let _ = simplelog::WriteLogger::init(log::LevelFilter::Info, simplelog::ConfigBuilder::new().add_filter_ignore_str("ort").add_filter_ignore_str("wasapi").build(), f); }
            let (store, saved) = Store::open(&dir);
            let voice = saved.voice.as_ref().and_then(|v| v.as_slice().try_into().ok());
            let engine = Engine::start(saved.sound.clone(), saved.devices.clone(), voice);
            engine.set_on(saved.on);
            let ready = if driver::installed() { driver::State::Ready } else { driver::State::Missing };
            let work = if own { dir.join("work") } else { app.path().app_cache_dir()?.join("work") };
            app.manage(App { camera: camera::open(app.handle(), saved.camera.clone()), camera_error: Default::default(), camera_pipe: Default::default(), looks: Mutex::new(saved.looks.clone()), files: Files::start(work, engine.ears()), sounds: Mutex::new(saved.sounds.clone()), dir: dir.clone(), talk_button: false.into(), decks: 0.into(), engine, prefs: Mutex::new(saved.prefs.clone()), presets: Mutex::new(saved.presets), store: Mutex::new(store), pipe: Default::default(), driver: Mutex::new(ready), driver_error: Default::default(), tray: Default::default(), menu: Default::default(), update: Default::default() });
            let h = app.handle().clone();
            if let Err(e) = keys::bind(&h, &saved.prefs, &saved.sounds) { log::warn!("{e}"); }
            h.state::<App>().apply_prefs(&saved.prefs);
            keys::watch_talk(h.clone()); control::serve(h.clone(), own); tools::serve(&h, own);
            let a = h.clone(); let clips = saved.sounds.clone();
            std::thread::spawn(move || { let s = a.state::<App>(); for c in clips { match clip::load(&dir.join("sounds").join(&c.file)) { Ok(d) => s.engine.board().set(&c.id, d), Err(e) => log::warn!("{}: {e}", c.name) } } let _ = a.emit("live", s.live()); });

            let open = MenuItem::with_id(app, "open", "Open Hush", true, None::<&str>)?;
            let on = CheckMenuItem::with_id(app, "on", "Clean my mic", true, saved.on, None::<&str>)?;
            let mute = CheckMenuItem::with_id(app, "mute", "Mute", true, false, None::<&str>)?;
            let cover = CheckMenuItem::with_id(app, "cover", "Cover my camera", true, false, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &PredefinedMenuItem::separator(app)?, &on, &mute, &cover, &PredefinedMenuItem::separator(app)?, &quit])?;
            *h.state::<App>().tray.lock() = Some([on, mute, cover]); *h.state::<App>().menu.lock() = Some(menu.clone());
            TrayIconBuilder::with_id("hush").icon(Image::from_bytes(include_bytes!("../icons/tray.png"))?).menu(&menu).show_menu_on_left_click(false)
                .on_menu_event(|app, e| { let s = app.state::<App>(); match e.id().as_ref() {
                    "open" => show(app), "update" => { show(app); let _ = app.emit("updates", ()); } "on" => { s.engine.set_on(!s.engine.is_on()); sync_tray(app); } "mute" => { s.set_mute(!s.engine.is_muted()); sync_tray(app); }
                    "cover" => { let _ = control::act(app, "cover", ""); } "quit" => app.exit(0), _ => {} } })
                .on_tray_icon_event(|t, e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { show(t.app_handle()) })
                .build(app)?;
            if !own { tauri::async_runtime::spawn(update::watch(h.clone())); }
            sync_tray(&h);
            paint_frame(&h, &saved.prefs);
            if !(hidden && saved.prefs.start_hidden) { show(&h); }

            // Levels for the window, 30 times a second, only while someone can see it.
            let a = h.clone();
            std::thread::spawn(move || { let mut seen = false; let mut n = 0u32; let mut old = vec![]; loop {
                std::thread::sleep(Duration::from_millis(33));
                if n % 8 == 0 { seen = a.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(true) && !w.is_minimized().unwrap_or(false)); }
                n = n.wrapping_add(1);
                let s = a.state::<App>();
                if seen && let Some(p) = &*s.pipe.lock() { let _ = p.send(Tick { frame: s.engine.frame(), files: s.files.playing() }); }
                if seen && n % 4 == 0 { let now = s.files.list(); if now != old { let _ = a.emit("files", &now); old = now; } }
            } });
            // Slower housekeeping: device and status changes, saving, and keeping the microphone plugged in.
            let a = h.clone();
            std::thread::spawn(move || { let mut seen = String::new(); let mut cam = String::new(); let mut tick = 0u32; loop {
                std::thread::sleep(Duration::from_millis(250)); tick += 1;
                let s = a.state::<App>();
                if tick % 4 == 0 { plug_in(&s, tick); camera::plug_in(&s, tick); s.store.lock().write(&s.saved()); control::check_recording(&a); }
                let l = s.live(); let now = serde_json::to_string(&(&l.status, &l.devices, l.driver, &l.driver_error, &l.sound.noise.engine, &l.deck)).unwrap_or_default();
                if now != seen { seen = now; let _ = a.emit("live", l); }
                if a.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(true)) { let v = camera::view(&s); let now = serde_json::to_string(&v).unwrap_or_default(); if now != cam { cam = now; let _ = a.emit("camera", v); } }
            } });
            Ok(())
        })
        .on_window_event(|w, e| {
            let app = w.app_handle(); let Some(s) = app.try_state::<App>() else { return };
            match e {
                WindowEvent::CloseRequested { api, .. } => {
                    s.engine.set_listen(Listen::Off); s.files.set_playing(false); s.camera.watch(None);
                    if s.prefs.lock().close_to_tray { api.prevent_close(); let _ = w.hide(); }
                    s.store.lock().write(&s.saved());
                }
                WindowEvent::ThemeChanged(_) => { let p = s.prefs.lock().clone(); if p.theme == "system" { paint_frame(app, &p); } }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![boot, camera::camera_pipe, camera::camera_watch, camera::set_look, camera::set_camera, camera::camera_test, camera::save_look, camera::delete_look, files_add, file_choose, file_remove, file_sound, file_tune, file_play, file_seek, file_original, file_wave, file_save, files_save, set_sound, set_devices, set_on, set_mute, listen, set_original, record, stop_record, export_take, start_check, cancel_check, check, forget_voice, reconnect, save_preset, delete_preset, set_prefs, add_sounds, set_sound_clip, remove_sound, act, open_recordings, add_stream_deck, set_autostart, install_driver, open_windows, update_check, update_install])
        .build(tauri::generate_context!())
        .expect("Hush could not start")
        .run(|app, e| if let tauri::RunEvent::Exit = e { finish(app); });
}

/// Keeps the Hush microphone connected whenever it is the chosen output.
fn plug_in(s: &App, tick: u32) {
    let state = *s.driver.lock();
    if matches!(state, driver::State::Installing | driver::State::Restart) { return; }
    if !driver::installed() { *s.driver.lock() = driver::State::Missing; return; }
    let d = s.engine.devices();
    let wanted = d.output == HUSH_MIC || (d.output.is_empty() && s.engine.list().inputs.iter().any(|i| i.kind == Kind::Hush)) || (d.output.is_empty() && s.engine.usb_port().is_some());
    if !wanted && !d.output.is_empty() { if s.engine.usb_port().is_some() { s.engine.stop_usb(); } *s.driver.lock() = driver::State::Ready; return; }
    if s.engine.usb_attached() { *s.driver.lock() = driver::State::Attached; *s.driver_error.lock() = None; return; }
    *s.driver.lock() = driver::State::Ready;
    // Try at once, then every five seconds.
    if s.engine.usb_port().is_none() || tick % 20 == 0 {
        match s.engine.start_usb().and_then(|p| driver::attach(p, hush_engine::usbmic::BUS_ID)) { Ok(()) => *s.driver_error.lock() = None, Err(e) => { log::warn!("attach: {e}"); *s.driver_error.lock() = Some(format!("Windows did not accept the Hush microphone: {e}")); } }
    }
}
