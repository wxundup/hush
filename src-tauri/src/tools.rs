//! What scripts and other programs may ask of Hush. The camera pictures themselves are handled in `hush_camera::tools`.
use crate::{App, camera, control};
use anyhow::{Context, Result, anyhow, bail, ensure};
use hush_camera::{live::Turned, look::Look};
use serde_json::{Value, json};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

pub fn serve(app: &AppHandle, test_copy: bool) {
    let a = app.clone(); app.state::<App>().camera.serve_tools(if test_copy { r"\\.\pipe\hush-tools-test" } else { r"\\.\pipe\hush-tools" }.into(), Arc::new(move |what, q| ask(&a, what, q)));
}

fn state(app: &AppHandle) -> Value {
    let s = app.state::<App>(); let mut v: Value = serde_json::from_str(&control::state(app)).unwrap_or_default(); let c = s.camera.setup(); let mut view = serde_json::to_value(camera::view(&s)).unwrap_or_default(); view["lookSettings"] = json!(c.look);
    v["camera"] = view; v
}

fn ask(app: &AppHandle, what: &str, q: &Value) -> Result<Value> {
    let s = app.state::<App>(); let text = |k: &str| q[k].as_str().unwrap_or(""); let act = |name: &str, id: &str| control::act(app, name, id).map_err(|e| anyhow!(e));
    match what {
        "hello" => return Ok(json!(env!("CARGO_PKG_VERSION"))),
        "state" => return Ok(state(app)),
        // Switches say what they should be, not "the other way", so a script can run twice.
        "switch" => {
            let on = q["on"].as_bool().context("\"on\" must be true or false.")?; let c = s.camera.setup();
            let (name, now) = match text("name") { "mute" => ("mute", s.engine.is_muted()), "clean" => ("clean", s.engine.is_on()), "voice" => ("voice", s.engine.sound().voice.on), "record" => ("record", s.engine.board().recorded().is_some()), "cover" => ("cover", s.camera.covered()), "look" => ("look", c.improve), n => bail!("Hush has no switch called \"{n}\".") };
            if now != on { act(name, "")?; }
        }
        "act" => { let n = text("name"); ensure!(["preset", "lookPreset", "sound", "stopSounds", "replay"].contains(&n), "Hush does not know how to {n}."); act(n, text("id"))?; }
        "look" => {
            let mut v = serde_json::to_value(s.camera.setup().look)?; merge(&mut v, &q["change"], "")?; let look: Look = serde_json::from_value(v).map_err(|e| anyhow!("The look does not accept that: {e}."))?;
            s.camera.change(|c| c.look = look); camera::tell(app); let _ = app.emit("camera", camera::view(&s));
        }
        "dial" => {
            let id = text("id"); let st = s.camera.status(); let d = st.dials.iter().find(|d| d.id == id).with_context(|| if st.dials.is_empty() { "The camera has to be running first.".to_string() } else { format!("This camera has no \"{id}\". It has: {}.", st.dials.iter().map(|d| d.id).collect::<Vec<_>>().join(", ")) })?;
            let v = match q["value"].as_i64() { Some(v) => { ensure!(d.can_manual, "This camera only sets {id} by itself."); Turned { value: (v as i32).clamp(d.min, d.max), auto: false } } None => Turned { value: if d.can_auto { d.value } else { d.def }, auto: d.can_auto } };
            let key = s.camera.cameras().chosen.context("No camera is plugged in.")?.key(); s.camera.change(|c| { c.rigs.entry(key).or_default().dials.insert(id.into(), v); });
        }
        _ => bail!("Hush does not know how to {what}."),
    }
    Ok(json!({}))
}

/// Puts the changes into the settings. A name that does not exist is an error, because otherwise a typo would do nothing without a word.
fn merge(into: &mut Value, change: &Value, at: &str) -> Result<()> {
    let (Value::Object(have), Value::Object(new)) = (&mut *into, change) else { if into.is_object() || change.is_object() { bail!("{} is {}.", if at.is_empty() { "The look" } else { at }, if into.is_object() { "a group of settings, not one value" } else { "one value, not a group" }); } *into = change.clone(); return Ok(()) };
    for (k, v) in new { let names = have.keys().cloned().collect::<Vec<_>>().join(", "); let path = if at.is_empty() { k.clone() } else { format!("{at}.{k}") }; merge(have.get_mut(k).with_context(|| format!("There is no \"{path}\". There is: {names}."))?, v, &path)?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_change_touches_only_what_it_names() {
        let mut v = serde_json::to_value(Look::default()).unwrap(); let old = v.clone(); merge(&mut v, &json!({ "blur": { "amount": 0.9 } }), "").unwrap(); assert_eq!(v["blur"]["amount"], 0.9); assert_eq!(v["blur"]["on"], old["blur"]["on"]); assert_eq!(v["light"], old["light"]);
        for bad in [json!({ "blurr": {} }), json!({ "blur": { "amont": 1 } }), json!({ "blur": 3 }), json!({ "blur": { "amount": {} } }), json!(null)] { let e = merge(&mut old.clone(), &bad, "").unwrap_err().to_string(); assert!(!e.is_empty(), "{bad}"); }
    }
}
