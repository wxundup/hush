//! Shortcuts that work inside games, and the push to talk key.
use crate::{App, control, store::{Clip, Prefs}};
use std::{sync::atomic::Ordering::Relaxed, time::{Duration, Instant}};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

/// Every shortcut that is set: the keys, what they do, and for which sound.
pub fn list(p: &Prefs, clips: &[Clip]) -> Vec<(String, &'static str, String)> {
    [(&p.mute_key, "mute"), (&p.toggle_key, "clean"), (&p.voice_key, "voice"), (&p.record_key, "record"), (&p.replay_key, "replay"), (&p.stop_key, "stopSounds"), (&p.cover_key, "cover"), (&p.look_key, "look"), (&p.blur_key, "blur")]
        .into_iter().map(|(k, a)| (k.clone(), a, String::new())).chain(clips.iter().map(|c| (c.key.clone(), "sound", c.id.clone()))).filter(|k| !k.0.is_empty()).collect()
}

pub fn bind(app: &AppHandle, p: &Prefs, clips: &[Clip]) -> Result<(), String> {
    let g = app.global_shortcut(); let _ = g.unregister_all();
    let all = list(p, clips); let mut wrong = None;
    for (i, (key, action, id)) in all.iter().enumerate() {
        if all[..i].iter().any(|o| o.0 == *key) { wrong.get_or_insert("Another shortcut in Hush already uses these keys.".to_string()); continue; }
        let (action, id) = (*action, id.clone());
        // One taken shortcut must not switch the others off.
        if g.on_shortcut(key.as_str(), move |app, _, e| if e.state == ShortcutState::Pressed && let Err(e) = control::act(app, action, &id) { control::say(app, &e); }).is_err() {
            wrong.get_or_insert(format!("{} is already used by another app, or is not a valid shortcut.", key.replace('+', " + ").replace("Key", "").replace("Digit", "")));
        }
    }
    wrong.map_or(Ok(()), Err)
}

/// Windows' number for a key or mouse button, from the name the window gives it.
fn code(k: &str) -> Option<i32> {
    let b = k.as_bytes();
    Some(match k {
        "Mouse3" => 0x04, "Mouse4" => 0x05, "Mouse5" => 0x06,
        "Space" => 0x20, "Tab" => 0x09, "CapsLock" => 0x14, "Enter" | "NumpadEnter" => 0x0D, "Backspace" => 0x08, "Backquote" => 0xC0, "Minus" => 0xBD, "Equal" => 0xBB,
        "BracketLeft" => 0xDB, "BracketRight" => 0xDD, "Backslash" => 0xDC, "IntlBackslash" => 0xE2, "Semicolon" => 0xBA, "Quote" => 0xDE, "Comma" => 0xBC, "Period" => 0xBE, "Slash" => 0xBF,
        "ShiftLeft" => 0xA0, "ShiftRight" => 0xA1, "ControlLeft" => 0xA2, "ControlRight" => 0xA3, "AltLeft" => 0xA4, "AltRight" => 0xA5, "MetaLeft" => 0x5B, "MetaRight" => 0x5C,
        "Insert" => 0x2D, "Delete" => 0x2E, "Home" => 0x24, "End" => 0x23, "PageUp" => 0x21, "PageDown" => 0x22, "ArrowLeft" => 0x25, "ArrowUp" => 0x26, "ArrowRight" => 0x27, "ArrowDown" => 0x28,
        "NumLock" => 0x90, "ScrollLock" => 0x91, "Pause" => 0x13,
        "NumpadMultiply" => 0x6A, "NumpadAdd" => 0x6B, "NumpadSubtract" => 0x6D, "NumpadDecimal" => 0x6E, "NumpadDivide" => 0x6F,
        _ if k.len() == 4 && k.starts_with("Key") => b[3] as i32,
        _ if k.len() == 6 && k.starts_with("Digit") => b[5] as i32,
        _ if k.len() == 7 && k.starts_with("Numpad") => 0x60 + (b[6] as i32 - 48),
        _ => { let n: i32 = k.strip_prefix('F')?.parse().ok()?; if !(1..=24).contains(&n) { return None; } 0x6F + n }
    })
}

pub fn can_watch(k: &str) -> bool { k.is_empty() || code(k).is_some() }

/// Looks at the key instead of claiming it, so the game still gets it.
pub fn watch_talk(app: AppHandle) {
    std::thread::spawn(move || { let mut up = Instant::now() - Duration::from_secs(9); loop {
        let s = app.state::<App>();
        let (mode, key, release) = { let p = s.prefs.lock(); (p.talk.clone(), code(&p.talk_key), p.talk_release) };
        let down = mode != "open" && key.is_some_and(|k| unsafe { GetAsyncKeyState(k) } < 0) || s.talk_button.load(Relaxed);
        if down { up = Instant::now(); }
        s.engine.set_held(if mode == "talk" { !down && up.elapsed().as_secs_f32() * 1000.0 > release } else { down });
        std::thread::sleep(Duration::from_millis(if mode == "open" { 20 } else { 5 }));
    } });
}

#[cfg(test)]
mod tests {
    use super::code;
    #[test]
    fn knows_the_keys_people_talk_with() {
        for (k, v) in [("KeyV", 0x56), ("Digit1", 0x31), ("F13", 0x7C), ("Numpad0", 0x60), ("Mouse4", 5), ("CapsLock", 0x14), ("NumpadEnter", 0x0D), ("MetaLeft", 0x5B), ("MetaRight", 0x5C), ("NumLock", 0x90)] { assert_eq!(code(k), Some(v), "{k}"); }
        for k in ["", "F25", "Fn", "KeyÉ", "Nope"] { assert_eq!(code(k), None, "{k}"); }
    }
}
