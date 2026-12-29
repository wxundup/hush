pub mod board;
pub mod chain;
pub mod check;
pub mod clip;
pub mod dsp;
pub mod echo;
pub mod effect;
pub mod engine;
pub mod files;
pub mod io;
pub mod level;
pub mod repair;
pub mod resample;
pub mod save;
pub mod settings;
pub mod spectral;
pub mod tone;
pub mod usbmic;
pub mod voice;

/// Tiny numbers make the CPU crawl. Flushing them to zero keeps the audio thread fast in silence.
pub fn flush_denormals() {
    #[cfg(target_arch = "x86_64")]
    #[allow(deprecated)]
    unsafe { use std::arch::x86_64::*; _mm_setcsr(_mm_getcsr() | 0x8040); }
}

/// Asks Windows to treat the current thread as audio work, ahead of games and browsers.
pub fn audio_thread() {
    flush_denormals();
    let mut task = 0;
    unsafe { let _ = windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW(windows::core::w!("Pro Audio"), &mut task); }
}

/// Every thread that talks to Windows audio needs COM; asking twice is harmless.
pub(crate) fn com() { unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); } }
