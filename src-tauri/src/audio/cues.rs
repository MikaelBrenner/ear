use std::{
    io::Cursor,
    sync::{
        mpsc::{self, SyncSender, TrySendError},
        Mutex,
    },
    thread::{self, JoinHandle},
};

use rodio::{OutputStream, OutputStreamHandle};

use super::SoundCuePlayer;
use crate::{
    domain::{SoundCue, SoundCuePack},
    error::{EarError, EarResult},
};

const CUE_QUEUE_CAPACITY: usize = 8;

/// Bounded-worker cue player. Only the worker touches rodio/output hardware.
pub struct RodioCuePlayer {
    requests: SyncSender<CueMessage>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl RodioCuePlayer {
    pub fn new() -> Self {
        let (requests, receiver) = mpsc::sync_channel(CUE_QUEUE_CAPACITY);
        let worker = thread::Builder::new()
            .name("ear-sound-cues".to_string())
            .spawn(move || cue_worker(receiver))
            .expect("failed to spawn Ear sound cue worker");
        Self {
            requests,
            worker: Mutex::new(Some(worker)),
        }
    }
}

impl Default for RodioCuePlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundCuePlayer for RodioCuePlayer {
    fn play(&self, pack: SoundCuePack, cue: SoundCue, volume: f32) -> EarResult<()> {
        validate_volume(volume)?;
        if cue_bytes(pack, cue).is_none() {
            return Ok(());
        }
        self.requests
            .try_send(CueMessage::Play(CueRequest { pack, cue, volume }))
            .map_err(|error| match error {
                TrySendError::Full(_) => {
                    EarError::Audio("sound cue queue is full; try again shortly".to_string())
                }
                TrySendError::Disconnected(_) => {
                    EarError::Audio("sound cue worker is not running".to_string())
                }
            })
    }
}

impl Drop for RodioCuePlayer {
    fn drop(&mut self) {
        let _ = self.requests.send(CueMessage::Shutdown);
        if let Ok(worker) = self.worker.get_mut() {
            if let Some(worker) = worker.take() {
                let _ = worker.join();
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct CueRequest {
    pack: SoundCuePack,
    cue: SoundCue,
    volume: f32,
}

enum CueMessage {
    Play(CueRequest),
    Shutdown,
}

struct CueOutput {
    // The handle alone does not keep the native output stream alive.
    _stream: OutputStream,
    handle: OutputStreamHandle,
}

fn cue_worker(receiver: mpsc::Receiver<CueMessage>) {
    let mut output: Option<CueOutput> = None;
    while let Ok(message) = receiver.recv() {
        match message {
            CueMessage::Shutdown => break,
            CueMessage::Play(request) => {
                if output.is_none() {
                    match OutputStream::try_default() {
                        Ok((stream, handle)) => {
                            output = Some(CueOutput {
                                _stream: stream,
                                handle,
                            });
                        }
                        Err(error) => {
                            tracing::warn!(%error, "failed to open sound cue output device");
                            continue;
                        }
                    }
                }

                let Some(bytes) = cue_bytes(request.pack, request.cue) else {
                    continue;
                };
                let Some(cue_output) = output.as_ref() else {
                    continue;
                };
                match cue_output.handle.play_once(Cursor::new(bytes)) {
                    Ok(sink) => {
                        sink.set_volume(request.volume);
                        // Blocking here is intentional: it never blocks cpal, Tauri IPC,
                        // or the caller. It also serializes overlapping cue previews.
                        sink.sleep_until_end();
                    }
                    Err(error) => {
                        tracing::warn!(%error, "failed to play sound cue");
                        output = None;
                    }
                }
            }
        }
    }
}

fn validate_volume(volume: f32) -> EarResult<()> {
    if volume.is_finite() && (0.0..=1.0).contains(&volume) {
        Ok(())
    } else {
        Err(EarError::Audio(
            "sound cue volume must be a finite value between 0 and 1".to_string(),
        ))
    }
}

fn cue_bytes(pack: SoundCuePack, cue: SoundCue) -> Option<&'static [u8]> {
    let bytes = match (pack, cue) {
        (SoundCuePack::Soft, SoundCue::Start) => {
            &include_bytes!("../../assets/cues/soft-start.wav")[..]
        }
        (SoundCuePack::Soft, SoundCue::Stop) => {
            &include_bytes!("../../assets/cues/soft-stop.wav")[..]
        }
        (SoundCuePack::Crisp, SoundCue::Start) => {
            &include_bytes!("../../assets/cues/crisp-start.wav")[..]
        }
        (SoundCuePack::Crisp, SoundCue::Stop) => {
            &include_bytes!("../../assets/cues/crisp-stop.wav")[..]
        }
        (SoundCuePack::Mechanical, SoundCue::Start) => {
            &include_bytes!("../../assets/cues/mechanical-start.wav")[..]
        }
        (SoundCuePack::Mechanical, SoundCue::Stop) => {
            &include_bytes!("../../assets/cues/mechanical-stop.wav")[..]
        }
        (SoundCuePack::Off, _) => return None,
    };
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_cue_is_valid_subtle_mono_pcm() {
        for pack in [
            SoundCuePack::Soft,
            SoundCuePack::Crisp,
            SoundCuePack::Mechanical,
        ] {
            for cue in [SoundCue::Start, SoundCue::Stop] {
                let bytes = cue_bytes(pack, cue).expect("cue asset");
                let mut reader = hound::WavReader::new(Cursor::new(bytes)).expect("decode cue");
                assert_eq!(reader.spec().channels, 1);
                assert_eq!(reader.spec().bits_per_sample, 16);
                assert_eq!(reader.spec().sample_rate, 22_050);
                let duration_ms = reader.duration() * 1_000 / reader.spec().sample_rate;
                assert!((50..=300).contains(&duration_ms));
                assert!(reader
                    .samples::<i16>()
                    .collect::<Result<Vec<_>, _>>()
                    .expect("PCM samples")
                    .iter()
                    .any(|sample| *sample != 0));
            }
        }
        assert!(cue_bytes(SoundCuePack::Off, SoundCue::Start).is_none());
        assert!(cue_bytes(SoundCuePack::Off, SoundCue::Stop).is_none());
    }

    #[test]
    fn cue_volume_is_finite_and_bounded() {
        for valid in [0.0, 0.5, 1.0] {
            validate_volume(valid).expect("valid volume");
        }
        for invalid in [-0.01, 1.01, f32::NAN, f32::INFINITY] {
            assert!(validate_volume(invalid).is_err());
        }
    }

    #[test]
    fn off_pack_is_a_headless_non_blocking_noop() {
        let player = RodioCuePlayer::new();
        player
            .play(SoundCuePack::Off, SoundCue::Start, 0.7)
            .expect("off cue");
    }
}
