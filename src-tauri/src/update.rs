//! Looks for a newer Hush on GitHub. Only an installer signed with Hush's own key, for exactly the version it claims to be, ever runs.
use crate::{App, finish};
use serde::Serialize;
use std::{path::Path, sync::OnceLock, time::Duration};
use tauri::{AppHandle, Emitter, Manager, menu::MenuItem};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// "idle", "checking", "current", "found", "loading" or "installing". `version` and `notes` belong to the newer Hush.
#[derive(Clone, Debug, Default, Serialize)]
pub struct View { state: &'static str, version: String, notes: String, progress: f32, error: Option<String> }
#[derive(Default)]
pub struct State { pub view: View, found: Option<Update> }

fn set(app: &AppHandle, f: impl FnOnce(&mut State)) { let v = { let s = app.state::<App>(); let mut u = s.update.lock(); f(&mut u); u.view.clone() }; let _ = app.emit("update", v); }

/// Every six hours, unless switched off. The first look waits until Windows has settled after a start.
pub async fn watch(app: AppHandle) {
    tokio::time::sleep(Duration::from_secs(20)).await;
    sweep(&std::env::temp_dir(), &app.package_info().name);
    loop { if app.state::<App>().prefs.lock().updates { check(app.clone(), false).await; } tokio::time::sleep(Duration::from_secs(6 * 3600)).await; }
}

/// The update library leaves its last installer in the temporary folder, about 57 MB each time.
fn sweep(dir: &Path, app: &str) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = f.file_name(); let Some(rest) = n.to_str().and_then(|n| n.strip_prefix(app)?.strip_prefix('-')) else { continue };
        if rest.starts_with(|c: char| c.is_ascii_digit()) && rest.contains("-updater-") { let _ = std::fs::remove_dir_all(f.path()); }
    }
}

pub async fn check(app: AppHandle, by_hand: bool) {
    let old = app.state::<App>().update.lock().view.state;
    if matches!(old, "checking" | "loading" | "installing") { return; }
    // A look nobody asked for leaves the window as it is until it has something to say.
    if by_hand { set(&app, |u| { u.view.state = "checking"; u.view.error = None; }); }
    let r = look(&app).await;
    set(&app, |u| match r {
        // The update was started while this was on its way.
        _ if matches!(u.view.state, "loading" | "installing") => {}
        Ok(Some(new)) if u.view.version == new.version => { u.view.state = "found"; u.found = Some(new); }
        Ok(Some(new)) => { u.view = View { state: "found", version: new.version.clone(), notes: new.body.clone().unwrap_or_default(), ..Default::default() }; u.found = Some(new); }
        Ok(None) => *u = State { view: View { state: "current", ..Default::default() }, found: None },
        // Being offline is only worth a word to someone who asked.
        Err(e) => { log::warn!("update check: {e}"); if by_hand { u.view.state = old; u.view.error = Some(explain(&e)); } }
    });
    let v = app.state::<App>().update.lock().view.clone(); if v.state == "found" { offer_in_tray(&app, &v.version); }
}

async fn look(app: &AppHandle) -> Result<Option<Update>, Error> {
    let a = app.clone();
    let new = app.updater_builder().timeout(Duration::from_secs(20)).configure_client(|c| c.connect_timeout(Duration::from_secs(20)).read_timeout(Duration::from_secs(30)))
        // The library restarts Hush the way it was started, which after a start with Windows means without a window. "/R" alone opens it normally.
        .restart_after_install(false).installer_arg("/R")
        .on_before_exit(move || finish(&a)).build()?.check().await?;
    // That limit is for the question. A download may take as long as it needs, as long as it keeps moving.
    Ok(new.map(|mut u| { u.timeout = None; u }))
}

/// Downloads the new version, checks its signature, and hands over to its installer, which starts Hush again.
pub async fn install(app: AppHandle) {
    if std::env::var_os("HUSH_DATA").is_some() { set(&app, |u| u.view.error = Some("This is a test copy. Update the installed Hush instead.".into())); return; }
    let mut new = None;
    set(&app, |u| if u.view.state == "found" { new = u.found.clone(); u.view.state = "loading"; u.view.progress = 0.0; u.view.error = None; });
    let Some(new) = new else { return };
    let (mut got, mut shown) = (0usize, 0.0f32);
    let r = new.download(|n, all| { got += n; let p = all.map_or(0.0, |a| got as f32 / a.max(1) as f32); if p - shown >= 0.01 { shown = p; set(&app, |u| u.view.progress = p); } }, || {}).await;
    let r = match r { Ok(b) => { set(&app, |u| { u.view.state = "installing"; u.view.progress = 1.0; }); new.install(b) } Err(e) => Err(e) };
    if let Err(e) = r { log::warn!("update: {e}"); set(&app, |u| { u.view.state = "found"; u.view.error = Some(explain(&e)); }); }
}

fn explain(e: &Error) -> String {
    match e {
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::SignedVersionMismatch { .. } | Error::MissingSignedVersion => "The download is not signed by Hush, so it was not installed.",
        Error::Io(_) => "Windows could not start the installer. Try again, or download Hush from its GitHub page.",
        _ => "Hush could not reach GitHub. Check your internet connection and try again.",
    }.into()
}

fn offer_in_tray(app: &AppHandle, version: &str) {
    static ITEM: OnceLock<MenuItem<tauri::Wry>> = OnceLock::new(); let text = format!("Update to {version}");
    if let Some(i) = ITEM.get() { let _ = i.set_text(text); return; }
    if let Some(m) = &*app.state::<App>().menu.lock() && let Ok(i) = MenuItem::with_id(app, "update", text, true, None::<&str>) && m.insert(&i, 1).is_ok() { let _ = ITEM.set(i); }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_old_installers_of_hush_are_swept_up() {
        let d = std::env::temp_dir().join(format!("hush-sweep-{}", std::process::id()));
        for n in ["Hush-0.2.1-updater-ab12", "Hush-notes", "Hush-my-updater-x", "Hush Test-0.2.1-updater-x", "Other-0.2.1-updater-x"] { std::fs::create_dir_all(d.join(n)).unwrap(); std::fs::write(d.join(n).join("a.exe"), b"x").unwrap(); }
        super::sweep(&d, "Hush"); let mut left: Vec<_> = std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect(); left.sort();
        assert_eq!(left, ["Hush Test-0.2.1-updater-x", "Hush-my-updater-x", "Hush-notes", "Other-0.2.1-updater-x"]); let _ = std::fs::remove_dir_all(d);
    }
}
