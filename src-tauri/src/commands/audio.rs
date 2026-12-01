use tauri::{AppHandle, Emitter, State};

use crate::{
    audio::{AudioEvent, AudioEventSink},
    domain::{AudioDeviceInfo, SoundCue, SoundCuePack},
    AppState,
};

pub struct TauriAudioEventSink {
    app: AppHandle,
}

impl TauriAudioEventSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl AudioEventSink for TauriAudioEventSink {
    fn emit(&self, event: AudioEvent) {
        let result = match event {
            AudioEvent::Level(payload) => self.app.emit("ear://audio-level", payload),
            AudioEvent::DeviceChanged(payload) => {
                self.app.emit("ear://audio-device-changed", payload)
            }
        };
        if let Err(error) = result {
            tracing::debug!(%error, "failed to emit audio event to the frontend");
        }
    }
}

#[tauri::command]
pub fn list_audio_devices(state: State<'_, AppState>) -> Result<Vec<AudioDeviceInfo>, String> {
    state
        .audio
        .list_input_devices()
        .map_err(|error| error.to_string())
}

/// Queue a cue preview and return immediately; rodio runs on its own worker.
#[tauri::command]
pub fn test_sound_cue(
    pack: SoundCuePack,
    cue: SoundCue,
    volume: f32,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .sound_cues
        .play(pack, cue, volume)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_level_event_uses_camel_case_ipc_fields() {
        let payload = serde_json::to_value(crate::domain::AudioLevelEvent {
            rms: 0.25,
            peak: 0.5,
            bars: vec![0.1, 0.2],
        })
        .expect("serialize audio level");
        assert_eq!(payload["rms"], 0.25);
        assert_eq!(payload["peak"], 0.5);
        let bars = payload["bars"].as_array().expect("bars array");
        assert_eq!(bars.len(), 2);
        assert!((bars[0].as_f64().expect("first bar") - 0.1).abs() < 1e-6);
        assert!((bars[1].as_f64().expect("second bar") - 0.2).abs() < 1e-6);
    }

    #[test]
    fn cue_ipc_enums_use_camel_case_values() {
        assert_eq!(
            serde_json::to_value(SoundCuePack::Mechanical).expect("pack"),
            "mechanical"
        );
        assert_eq!(serde_json::to_value(SoundCue::Start).expect("cue"), "start");
    }
}
