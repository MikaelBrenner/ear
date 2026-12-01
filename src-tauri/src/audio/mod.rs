mod capture;
mod cues;
mod level;
mod processing;
mod wav;

use std::sync::Arc;

pub use self::capture::CpalAudioEngine;
pub use self::cues::RodioCuePlayer;
use crate::domain::{
    AudioDeviceChangedEvent, AudioDeviceInfo, AudioLevelEvent, SoundCue, SoundCuePack,
};
use crate::error::EarResult;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
pub const PRE_ROLL_MS: usize = 250;
pub const PRE_ROLL_SAMPLES: usize = TARGET_SAMPLE_RATE as usize * PRE_ROLL_MS / 1_000;

/// 16kHz mono float32 audio buffer produced by `AudioCaptureEngine`.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioClip {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    pub duration_ms: u64,
}

impl AudioClip {
    pub fn new(samples: Vec<f32>) -> Self {
        let duration_ms = (samples.len() as u64 * 1_000) / u64::from(TARGET_SAMPLE_RATE);
        Self {
            sample_rate: TARGET_SAMPLE_RATE,
            samples,
            duration_ms,
        }
    }
}

/// Backend-owned audio events, kept behind a trait for headless tests.
#[derive(Debug, Clone)]
pub enum AudioEvent {
    Level(AudioLevelEvent),
    DeviceChanged(AudioDeviceChangedEvent),
}

pub trait AudioEventSink: Send + Sync {
    fn emit(&self, event: AudioEvent);
}

#[derive(Debug, Default)]
pub struct NullAudioEventSink;

impl AudioEventSink for NullAudioEventSink {
    fn emit(&self, _event: AudioEvent) {}
}

/// Cross-platform microphone capture contract.
pub trait AudioCaptureEngine: Send + Sync {
    fn list_input_devices(&self) -> EarResult<Vec<AudioDeviceInfo>>;

    /// Keep the selected input open and retain a bounded in-memory pre-roll buffer.
    fn arm(&self, preferred_device_id: Option<&str>) -> EarResult<()>;

    fn start(&self, preferred_device_id: Option<&str>) -> EarResult<()>;
    fn stop(&self) -> EarResult<AudioClip>;
    fn cancel(&self) -> EarResult<()>;
}

/// Non-blocking sound cue playback contract used by recording and preview commands.
pub trait SoundCuePlayer: Send + Sync {
    fn play(&self, pack: SoundCuePack, cue: SoundCue, volume: f32) -> EarResult<()>;
}

pub type SharedAudioEventSink = Arc<dyn AudioEventSink>;
