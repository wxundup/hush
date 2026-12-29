//! Removes sound from your speakers that leaks back into the mic (WebRTC's AEC3).
use crate::{dsp::*, settings::*};
use sonora::{AudioProcessing, Config, StreamConfig, config::{EchoCanceller, MaxProcessingRate, Pipeline}};
use sonora_aec3::config::EchoCanceller3Config;

pub struct EchoRemover { apm: Option<(EchoLevel, AudioProcessing)>, pub db: f32 }
impl EchoRemover {
    /// Measured in tests: the band splitter inside AEC3 delays the voice by this much.
    pub const DELAY: usize = 431;
    pub fn new() -> Self { Self { apm: None, db: 0.0 } }
    pub fn active(&self) -> bool { self.apm.is_some() }
    fn build(level: EchoLevel) -> AudioProcessing {
        let mut a = EchoCanceller3Config::default();
        match level {
            EchoLevel::Gentle => {
                // Let more echo through before ducking, so talking over game audio keeps your voice whole.
                for t in [&mut a.suppressor.normal_tuning, &mut a.suppressor.nearend_tuning] { t.mask_lf.enr_transparent *= 2.5; t.mask_lf.enr_suppress *= 2.5; t.mask_hf.enr_transparent *= 2.5; t.mask_hf.enr_suppress *= 2.5; }
            }
            EchoLevel::Balanced => {}
            EchoLevel::Strong => {
                a.ep_strength.default_gain *= 2.5;
                for t in [&mut a.suppressor.normal_tuning, &mut a.suppressor.nearend_tuning] { t.mask_lf.enr_transparent *= 0.4; t.mask_lf.enr_suppress *= 0.4; t.mask_hf.enr_transparent *= 0.4; t.mask_hf.enr_suppress *= 0.4; }
            }
        }
        // Mic and speakers are usually two devices with two clocks.
        a.echo_removal_control.has_clock_drift = true;
        AudioProcessing::builder()
            .config(Config {
                pipeline: Pipeline { maximum_internal_processing_rate: MaxProcessingRate::Rate48kHz, multi_channel_render: false, multi_channel_capture: false, ..Default::default() },
                echo_canceller: Some(EchoCanceller { enforce_high_pass_filtering: false, ..Default::default() }),
                ..Default::default()
            })
            .echo_canceller3_config(a)
            .capture_config(StreamConfig::new(48_000, 1))
            .render_config(StreamConfig::new(48_000, 1))
            .build()
    }
    pub fn run(&mut self, x: &mut Hop, reference: &Hop, s: &SpeakerEcho) {
        if !s.on { self.apm = None; self.db = 0.0; return; }
        if self.apm.as_ref().is_none_or(|a| a.0 != s.level) { self.apm = Some((s.level, Self::build(s.level))); }
        let apm = &mut self.apm.as_mut().unwrap().1;
        let before = power(x);
        let mut out = [0f32; HOP];
        let _ = apm.process_render_f32(&[reference], &mut [&mut out]);
        if apm.process_capture_f32(&[&x[..]], &mut [&mut out]).is_ok() { x.copy_from_slice(&out); }
        let d = if power(reference) > 1e-8 { pow_db((power(x) + 1e-10) / (before + 1e-10)).clamp(-60.0, 0.0) } else { 0.0 };
        self.db += (d - self.db) * 0.2;
    }
}
