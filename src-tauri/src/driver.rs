//! Plugs the Hush microphone into Windows through the Microsoft-signed usbip-win2 driver.
use anyhow::{Context, Result, bail};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command};
use windows::{Win32::{Foundation::{CloseHandle, WAIT_OBJECT_0}, System::Threading::{GetExitCodeProcess, WaitForSingleObject}, UI::{Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW}, WindowsAndMessaging::SW_SHOWNORMAL}}, core::{HSTRING, PCWSTR, w}};

pub const FILE: &str = "driver/USBip-0.9.8.1-x64.exe";
const SHA256: &str = "38cad6d4432b52d5bb9409d9ad03b72fdffc4ada4cd3a48fbeca1a2752a8518a";
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State { Missing, Installing, Restart, Ready, Attached }

fn tool() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("ProgramFiles")?).join("USBip").join("usbip.exe");
    p.exists().then_some(p)
}
pub fn installed() -> bool { tool().is_some() }

/// Runs the driver's own installer after checking it is exactly the file Hush was built with.
/// Returns true when Windows needs a restart first.
pub fn install(setup: &Path) -> Result<bool> {
    let bytes = std::fs::read(setup).with_context(|| format!("the driver installer is missing from {}", setup.display()))?;
    let hash: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if hash != SHA256 { bail!("The driver installer has been changed since Hush was built, so it was not started. Reinstall Hush."); }
    let file = HSTRING::from(setup.as_os_str());
    let args = w!("/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /RESTARTEXITCODE=3010 /TYPE=compact /COMPONENTS=\"main,client\" /TASKS=\"vcredist\"");
    let mut info = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: w!("runas"), lpFile: PCWSTR(file.as_ptr()), lpParameters: args, nShow: SW_SHOWNORMAL.0, ..Default::default() };
    unsafe {
        if ShellExecuteExW(&mut info).is_err() { bail!("Windows did not get permission to install the driver. Nothing was changed."); }
        let done = WaitForSingleObject(info.hProcess, 5 * 60 * 1000) == WAIT_OBJECT_0;
        let mut code = 0; let _ = GetExitCodeProcess(info.hProcess, &mut code); let _ = CloseHandle(info.hProcess);
        if !done { bail!("The driver installer is still running after five minutes. Finish it, then try again."); }
        match code { 0 => Ok(false), 3010 => Ok(true), c => bail!("The driver installer stopped with code {c}. Nothing else was changed.") }
    }
}

/// Connects the virtual cable. Quick and silent; the server is Hush itself on this computer.
pub fn attach(port: u16) -> Result<()> {
    let t = tool().context("the driver is not installed")?;
    let out = Command::new(t).args(["-t", &port.to_string(), "attach", "-r", "127.0.0.1", "-b", hush_engine::usbmic::BUS_ID, "--once", "--receive-mode", "low-latency"]).creation_flags(NO_WINDOW).output()?;
    if !out.status.success() { bail!("{}", String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or("the driver refused the connection").to_string()); }
    Ok(())
}
