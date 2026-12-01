use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    Device, SampleFormat, SizedSample, Stream, StreamConfig,
};
use ringbuf::{
    traits::{Consumer, Producer, Split},
    HeapCons, HeapProd, HeapRb,
};

use super::{
    level::{silent_level, AudioLevelMeter, WaveformLevels, LEVEL_INTERVAL},
    processing::{mixdown_frame, CaptureProcessor},
    AudioCaptureEngine, AudioClip, AudioEvent, SharedAudioEventSink,
};
use crate::{
    domain::{AudioDeviceChangedEvent, AudioDeviceInfo, AudioLevelEvent},
    error::{EarError, EarResult},
};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
const CONTROLLER_TICK: Duration = Duration::from_millis(5);
const DEVICE_POLL_INTERVAL: Duration = Duration::from_millis(500);
const RAW_RING_SECONDS: usize = 2;

/// cpal-backed engine whose stream and resampler live on one dedicated controller thread.
pub struct CpalAudioEngine {
    commands: mpsc::Sender<ControllerCommand>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl CpalAudioEngine {
    pub fn new(events: SharedAudioEventSink) -> Self {
        let (commands, receiver) = mpsc::channel();
        let callback_commands = commands.clone();
        let worker = thread::Builder::new()
            .name("ear-audio-controller".to_string())
            .spawn(move || {
                AudioController::new(receiver, callback_commands, events).run();
            })
            .expect("failed to spawn Ear audio controller");
        Self {
            commands,
            worker: Mutex::new(Some(worker)),
        }
    }

    fn request<T>(
        &self,
        command: impl FnOnce(SyncSender<EarResult<T>>) -> ControllerCommand,
    ) -> EarResult<T>
    where
        T: Send + 'static,
    {
        let (reply, response) = mpsc::sync_channel(1);
        self.commands
            .send(command(reply))
            .map_err(|_| EarError::Audio("audio controller is not running".to_string()))?;
        response.recv_timeout(COMMAND_TIMEOUT).map_err(|error| {
            EarError::Audio(format!("audio controller request timed out: {error}"))
        })?
    }
}

impl AudioCaptureEngine for CpalAudioEngine {
    fn list_input_devices(&self) -> EarResult<Vec<AudioDeviceInfo>> {
        Ok(enumerate_devices()?.infos)
    }

    fn arm(&self, preferred_device_id: Option<&str>) -> EarResult<()> {
        let preferred = normalize_preferred(preferred_device_id);
        self.request(|reply| ControllerCommand::Arm { preferred, reply })
    }

    fn start(&self, preferred_device_id: Option<&str>) -> EarResult<()> {
        let preferred = normalize_preferred(preferred_device_id);
        self.request(|reply| ControllerCommand::Start { preferred, reply })
    }

    fn stop(&self) -> EarResult<AudioClip> {
        self.request(|reply| ControllerCommand::Stop { reply })
    }

    fn cancel(&self) -> EarResult<()> {
        self.request(|reply| ControllerCommand::Cancel { reply })
    }
}

impl Drop for CpalAudioEngine {
    fn drop(&mut self) {
        let _ = self.commands.send(ControllerCommand::Shutdown);
        if let Ok(worker) = self.worker.get_mut() {
            if let Some(worker) = worker.take() {
                let _ = worker.join();
            }
        }
    }
}

enum ControllerCommand {
    Arm {
        preferred: Option<String>,
        reply: SyncSender<EarResult<()>>,
    },
    Start {
        preferred: Option<String>,
        reply: SyncSender<EarResult<()>>,
    },
    Stop {
        reply: SyncSender<EarResult<AudioClip>>,
    },
    Cancel {
        reply: SyncSender<EarResult<()>>,
    },
    StreamError {
        generation: u64,
        message: String,
    },
    Shutdown,
}

struct DeviceInventory {
    infos: Vec<AudioDeviceInfo>,
    devices: Vec<Device>,
}

#[derive(Debug, Clone)]
struct SelectedDevice {
    index: usize,
    fell_back: bool,
}

struct CaptureSession {
    generation: u64,
    device: AudioDeviceInfo,
    preferred_id: Option<String>,
    native_sample_rate: u32,
    processor: CaptureProcessor,
    consumer: HeapCons<f32>,
    dropped_frames: Arc<AtomicU64>,
    // Kept alive for the entire session; dropping it disconnects the callback.
    _stream: Stream,
}

struct AudioController {
    receiver: Receiver<ControllerCommand>,
    callback_commands: mpsc::Sender<ControllerCommand>,
    events: SharedAudioEventSink,
    meter: Arc<AudioLevelMeter>,
    waveform: WaveformLevels,
    session: Option<CaptureSession>,
    preferred: Option<String>,
    recording: bool,
    completed_clip: Option<AudioClip>,
    generation: u64,
    last_level_emit: Instant,
    last_device_poll: Instant,
    last_devices: Vec<AudioDeviceInfo>,
}

impl AudioController {
    fn new(
        receiver: Receiver<ControllerCommand>,
        callback_commands: mpsc::Sender<ControllerCommand>,
        events: SharedAudioEventSink,
    ) -> Self {
        let now = Instant::now();
        Self {
            receiver,
            callback_commands,
            events,
            meter: Arc::new(AudioLevelMeter::default()),
            waveform: WaveformLevels::new(),
            session: None,
            preferred: None,
            recording: false,
            completed_clip: None,
            generation: 0,
            last_level_emit: now,
            last_device_poll: now,
            last_devices: Vec::new(),
        }
    }

    fn run(mut self) {
        loop {
            match self.receiver.recv_timeout(CONTROLLER_TICK) {
                Ok(ControllerCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(command) => self.handle_command(command),
                Err(RecvTimeoutError::Timeout) => {}
            }

            self.process_pending_audio();
            self.emit_level_if_due();
            self.poll_devices_if_due();
        }

        self.emit(silent_level_event());
    }

    fn handle_command(&mut self, command: ControllerCommand) {
        match command {
            ControllerCommand::Arm { preferred, reply } => {
                let _ = reply.send(self.arm_or_start(preferred, false));
            }
            ControllerCommand::Start { preferred, reply } => {
                let _ = reply.send(self.arm_or_start(preferred, true));
            }
            ControllerCommand::Stop { reply } => {
                let _ = reply.send(self.stop_recording());
            }
            ControllerCommand::Cancel { reply } => {
                self.cancel_recording();
                let _ = reply.send(Ok(()));
            }
            ControllerCommand::StreamError {
                generation,
                message,
            } => self.handle_stream_error(generation, &message),
            ControllerCommand::Shutdown => unreachable!("shutdown handled by controller loop"),
        }
    }

    fn arm_or_start(&mut self, preferred: Option<String>, start: bool) -> EarResult<()> {
        if self.recording {
            return Err(EarError::Audio(
                "a microphone recording is already active".to_string(),
            ));
        }
        if start && self.completed_clip.is_some() {
            return Err(EarError::Audio(
                "retrieve the disconnected recording with stop before starting again".to_string(),
            ));
        }
        // Retain the requested selection even if no device is currently attached,
        // so a later hot-plug can arm the intended microphone.
        self.preferred = preferred.clone();

        let inventory = enumerate_devices()?;
        let selected = select_device(&inventory.infos, preferred.as_deref())?;
        let selected_id = &inventory.infos[selected.index].id;
        let rebuild = match self.session.as_ref() {
            Some(session) => session.device.id != *selected_id || session.preferred_id != preferred,
            None => true,
        };

        if rebuild {
            self.session = None;
            let device = inventory
                .devices
                .into_iter()
                .nth(selected.index)
                .ok_or_else(|| EarError::Audio("selected microphone disappeared".to_string()))?;
            let info = inventory.infos[selected.index].clone();
            self.generation += 1;
            self.session =
                Some(self.build_session(device, info, preferred.clone(), self.generation)?);
        }

        self.preferred = preferred;
        self.last_devices = inventory.infos.clone();
        if start {
            let session = self
                .session
                .as_mut()
                .ok_or_else(|| EarError::Audio("microphone stream is unavailable".to_string()))?;
            session.processor.start_recording();
            self.recording = true;
            self.waveform.reset();
            self.meter.reset();
            self.last_level_emit = Instant::now() - LEVEL_INTERVAL;
        }

        if rebuild || selected.fell_back {
            self.emit_devices(&inventory.infos);
        }
        Ok(())
    }

    fn build_session(
        &self,
        device: Device,
        info: AudioDeviceInfo,
        preferred_id: Option<String>,
        generation: u64,
    ) -> EarResult<CaptureSession> {
        let supported = device.default_input_config().map_err(|error| {
            EarError::Audio(format!(
                "failed to read input configuration for '{}': {error}",
                info.name
            ))
        })?;
        let native_sample_rate = supported.sample_rate().0;
        let channels = usize::from(supported.channels());
        if channels == 0 {
            return Err(EarError::Audio(format!(
                "input device '{}' reported zero channels",
                info.name
            )));
        }
        let config = StreamConfig::from(supported.clone());
        let ring_capacity = (native_sample_rate as usize)
            .saturating_mul(RAW_RING_SECONDS)
            .max(4_096);
        let ring = HeapRb::<f32>::new(ring_capacity);
        let (producer, consumer) = ring.split();
        let dropped_frames = Arc::new(AtomicU64::new(0));
        let stream = build_input_stream(
            &device,
            &config,
            supported.sample_format(),
            channels,
            producer,
            self.meter.clone(),
            dropped_frames.clone(),
            self.callback_commands.clone(),
            generation,
        )?;
        stream.play().map_err(|error| {
            EarError::Audio(format!(
                "failed to start microphone '{}': {error}",
                info.name
            ))
        })?;

        Ok(CaptureSession {
            generation,
            device: info,
            preferred_id,
            native_sample_rate,
            processor: CaptureProcessor::new(native_sample_rate)?,
            consumer,
            dropped_frames,
            _stream: stream,
        })
    }

    fn process_pending_audio(&mut self) {
        let result = if let Some(session) = self.session.as_mut() {
            drain_session(session)
        } else {
            Ok(())
        };
        if let Err(error) = result {
            tracing::warn!(%error, "audio processing failed; rebuilding the input stream");
            self.finalize_active_session();
            self.recover_after_device_loss();
        }
    }

    fn emit_level_if_due(&mut self) {
        if !self.recording || self.last_level_emit.elapsed() < LEVEL_INTERVAL {
            return;
        }
        self.last_level_emit = Instant::now();
        let event = self.waveform.tick(self.meter.snapshot());
        self.emit(event);
    }

    fn stop_recording(&mut self) -> EarResult<AudioClip> {
        if !self.recording {
            if let Some(clip) = self.completed_clip.take() {
                self.emit(silent_level_event());
                return Ok(clip);
            }
            return Err(EarError::Audio(
                "no microphone recording is active".to_string(),
            ));
        }

        let session = self.session.as_mut().ok_or_else(|| {
            EarError::Audio("active microphone stream is unavailable".to_string())
        })?;
        drain_session(session)?;
        let replacement = CaptureProcessor::new(session.native_sample_rate)?;
        let processor = std::mem::replace(&mut session.processor, replacement);
        let clip = processor.finish();
        self.recording = false;
        self.waveform.reset();
        self.meter.reset();
        self.emit(silent_level_event());
        clip
    }

    fn cancel_recording(&mut self) {
        if let Some(session) = self.session.as_mut() {
            while session.consumer.try_pop().is_some() {}
            if let Ok(replacement) = CaptureProcessor::new(session.native_sample_rate) {
                session.processor = replacement;
            }
        }
        self.recording = false;
        self.completed_clip = None;
        self.waveform.reset();
        self.meter.reset();
        self.emit(silent_level_event());
    }

    fn handle_stream_error(&mut self, generation: u64, message: &str) {
        if self.session.as_ref().map(|session| session.generation) != Some(generation) {
            return;
        }
        tracing::warn!(error = message, "microphone stream ended unexpectedly");
        self.finalize_active_session();
        self.recover_after_device_loss();
    }

    fn finalize_active_session(&mut self) {
        let Some(mut session) = self.session.take() else {
            self.recording = false;
            return;
        };
        let was_recording = self.recording;
        self.recording = false;
        let clip = drain_session(&mut session)
            .map_err(|error| error.to_string())
            .and_then(|_| {
                session
                    .processor
                    .finish()
                    .map_err(|error| error.to_string())
            });
        match (was_recording, clip) {
            (true, Ok(clip)) => self.completed_clip = Some(clip),
            (true, Err(error)) => {
                tracing::warn!(%error, "failed to finalize disconnected microphone audio")
            }
            (false, _) => {}
        }
        self.waveform.reset();
        self.meter.reset();
        self.emit(silent_level_event());
    }

    fn recover_after_device_loss(&mut self) {
        match enumerate_devices() {
            Ok(inventory) => {
                let infos = inventory.infos.clone();
                if let Ok(selected) = select_device(&infos, self.preferred.as_deref()) {
                    let device = inventory.devices.into_iter().nth(selected.index);
                    if let Some(device) = device {
                        self.generation += 1;
                        match self.build_session(
                            device,
                            infos[selected.index].clone(),
                            self.preferred.clone(),
                            self.generation,
                        ) {
                            Ok(session) => self.session = Some(session),
                            Err(error) => {
                                tracing::warn!(%error, "failed to reopen fallback microphone")
                            }
                        }
                    }
                }
                self.last_devices = infos.clone();
                self.emit_devices(&infos);
            }
            Err(error) => {
                tracing::warn!(%error, "failed to enumerate microphones after device loss");
                self.last_devices.clear();
                self.emit_devices(&[]);
            }
        }
    }

    fn poll_devices_if_due(&mut self) {
        if self.last_device_poll.elapsed() < DEVICE_POLL_INTERVAL {
            return;
        }
        self.last_device_poll = Instant::now();

        if let Some(session) = self.session.as_ref() {
            let dropped = session.dropped_frames.swap(0, Ordering::AcqRel);
            if dropped > 0 {
                tracing::warn!(dropped, "audio input ring full; frames were dropped");
            }
        }

        let inventory = match enumerate_devices() {
            Ok(inventory) => inventory,
            Err(error) => {
                tracing::debug!(%error, "microphone inventory poll failed");
                return;
            }
        };
        let infos = inventory.infos.clone();
        let changed = infos != self.last_devices;
        let current = self.session.as_ref().map(|session| session.device.clone());
        let current_available = current
            .as_ref()
            .is_some_and(|current| infos.iter().any(|device| device.id == current.id));
        let selected = select_device(&infos, self.preferred.as_deref()).ok();
        let selection_changed = match (&current, &selected) {
            (Some(current), Some(selected)) => current.id != infos[selected.index].id,
            (None, Some(_)) => true,
            _ => false,
        };
        let action = device_action(current_available, selection_changed, self.recording);

        if matches!(action, DeviceAction::FinalizeAndRebuild) {
            self.finalize_active_session();
        }
        let had_session = current.is_some();
        let rebuild = matches!(
            action,
            DeviceAction::Rebuild | DeviceAction::FinalizeAndRebuild
        ) && (had_session || changed);
        if rebuild {
            self.session = None;
            if let Some(selected) = selected {
                let device = inventory.devices.into_iter().nth(selected.index);
                if let Some(device) = device {
                    self.generation += 1;
                    match self.build_session(
                        device,
                        infos[selected.index].clone(),
                        self.preferred.clone(),
                        self.generation,
                    ) {
                        Ok(session) => self.session = Some(session),
                        Err(error) => {
                            tracing::warn!(%error, "failed to reopen hot-plugged microphone")
                        }
                    }
                }
            }
        }

        self.last_devices = infos.clone();
        if changed || rebuild {
            self.emit_devices(&infos);
        }
    }

    fn emit(&self, event: AudioLevelEvent) {
        self.events.emit(AudioEvent::Level(event));
    }

    fn emit_devices(&self, devices: &[AudioDeviceInfo]) {
        let active_device = self
            .session
            .as_ref()
            .map(|session| session.device.id.clone())
            .unwrap_or_default();
        self.events
            .emit(AudioEvent::DeviceChanged(AudioDeviceChangedEvent {
                active_device,
                available_devices: devices.to_vec(),
            }));
    }
}

fn silent_level_event() -> AudioLevelEvent {
    silent_level()
}

fn normalize_preferred(preferred: Option<&str>) -> Option<String> {
    preferred
        .map(str::trim)
        .filter(|preferred| !preferred.is_empty())
        .map(ToOwned::to_owned)
}

fn enumerate_devices() -> EarResult<DeviceInventory> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|device| device.name().ok());
    let devices = host
        .input_devices()
        .map_err(|error| EarError::Audio(format!("failed to enumerate microphones: {error}")))?;

    let mut infos = Vec::new();
    let mut native_devices = Vec::new();
    let mut name_counts = HashMap::<String, usize>::new();
    let mut default_marked = false;
    for device in devices {
        let name = match device.name() {
            Ok(name) => name,
            Err(error) => {
                tracing::debug!(%error, "skipping unavailable input device");
                continue;
            }
        };
        let count = name_counts.entry(name.clone()).or_default();
        *count += 1;
        let id = if *count == 1 {
            name.clone()
        } else {
            format!("{name} #{}", *count)
        };
        let is_default = !default_marked && default_name.as_deref() == Some(name.as_str());
        default_marked |= is_default;
        infos.push(AudioDeviceInfo {
            id,
            name,
            is_default,
        });
        native_devices.push(device);
    }
    Ok(DeviceInventory {
        infos,
        devices: native_devices,
    })
}

fn select_device(
    devices: &[AudioDeviceInfo],
    preferred: Option<&str>,
) -> EarResult<SelectedDevice> {
    if devices.is_empty() {
        return Err(EarError::Audio(
            "no microphone input devices are available".to_string(),
        ));
    }
    let default_index = devices
        .iter()
        .position(|device| device.is_default)
        .unwrap_or(0);
    let Some(preferred) = normalize_preferred(preferred) else {
        return Ok(SelectedDevice {
            index: default_index,
            fell_back: false,
        });
    };

    if let Some(index) = devices.iter().position(|device| device.id == preferred) {
        Ok(SelectedDevice {
            index,
            fell_back: false,
        })
    } else {
        Ok(SelectedDevice {
            index: default_index,
            fell_back: true,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeviceAction {
    Keep,
    Rebuild,
    FinalizeAndRebuild,
}

fn device_action(
    current_available: bool,
    selection_changed: bool,
    recording: bool,
) -> DeviceAction {
    if !current_available {
        if recording {
            DeviceAction::FinalizeAndRebuild
        } else {
            DeviceAction::Rebuild
        }
    } else if selection_changed && !recording {
        DeviceAction::Rebuild
    } else {
        DeviceAction::Keep
    }
}

#[allow(clippy::too_many_arguments)]
fn build_input_stream(
    device: &Device,
    config: &StreamConfig,
    format: SampleFormat,
    channels: usize,
    producer: HeapProd<f32>,
    meter: Arc<AudioLevelMeter>,
    dropped_frames: Arc<AtomicU64>,
    commands: mpsc::Sender<ControllerCommand>,
    generation: u64,
) -> EarResult<Stream> {
    macro_rules! build {
        ($sample:ty) => {
            build_typed_input_stream::<$sample>(
                device,
                config,
                channels,
                producer,
                meter,
                dropped_frames,
                commands,
                generation,
            )
        };
    }

    match format {
        SampleFormat::I8 => build!(i8),
        SampleFormat::I16 => build!(i16),
        SampleFormat::I32 => build!(i32),
        SampleFormat::I64 => build!(i64),
        SampleFormat::U8 => build!(u8),
        SampleFormat::U16 => build!(u16),
        SampleFormat::U32 => build!(u32),
        SampleFormat::U64 => build!(u64),
        SampleFormat::F32 => build!(f32),
        SampleFormat::F64 => build!(f64),
        other => Err(EarError::Audio(format!(
            "unsupported microphone sample format: {other}"
        ))),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_typed_input_stream<T: SizedSample>(
    device: &Device,
    config: &StreamConfig,
    channels: usize,
    mut producer: HeapProd<f32>,
    meter: Arc<AudioLevelMeter>,
    dropped_frames: Arc<AtomicU64>,
    commands: mpsc::Sender<ControllerCommand>,
    generation: u64,
) -> EarResult<Stream>
where
    f32: cpal::FromSample<T>,
{
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                let mut sum_squares = 0.0;
                let mut peak = 0.0_f32;
                let mut frames = 0_usize;
                for frame in data.chunks_exact(channels) {
                    let sample = mixdown_frame(frame);
                    sum_squares += sample * sample;
                    peak = peak.max(sample.abs());
                    frames += 1;
                    if producer.try_push(sample).is_err() {
                        dropped_frames.fetch_add(1, Ordering::Relaxed);
                    }
                }
                meter.publish(sum_squares, peak, frames);
            },
            move |error| {
                let _ = commands.send(ControllerCommand::StreamError {
                    generation,
                    message: error.to_string(),
                });
            },
            None,
        )
        .map_err(|error| EarError::Audio(format!("failed to open microphone stream: {error}")))
}

fn drain_session(session: &mut CaptureSession) -> EarResult<()> {
    let mut samples = Vec::with_capacity(4_096);
    while let Some(sample) = session.consumer.try_pop() {
        samples.push(sample);
        if samples.len() == 4_096 {
            session.processor.push_native(&samples)?;
            samples.clear();
        }
    }
    if !samples.is_empty() {
        session.processor.push_native(&samples)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn devices() -> Vec<AudioDeviceInfo> {
        vec![
            AudioDeviceInfo {
                id: "default-mic".to_string(),
                name: "Default Microphone".to_string(),
                is_default: true,
            },
            AudioDeviceInfo {
                id: "usb-mic".to_string(),
                name: "USB Microphone".to_string(),
                is_default: false,
            },
        ]
    }

    #[test]
    fn device_selection_follows_default_and_honors_preference() {
        let devices = devices();
        let default = select_device(&devices, None).expect("select default");
        assert_eq!(default.index, 0);
        assert!(!default.fell_back);

        let usb = select_device(&devices, Some("usb-mic")).expect("select USB");
        assert_eq!(usb.index, 1);
        assert!(!usb.fell_back);
    }

    #[test]
    fn missing_configured_device_falls_back_to_default() {
        let selected = select_device(&devices(), Some("disconnected-mic")).expect("fallback");
        assert_eq!(selected.index, 0);
        assert!(selected.fell_back);
        assert!(select_device(&[], None).is_err());
    }

    #[test]
    fn mid_recording_disconnect_finalizes_before_rebuilding() {
        assert_eq!(
            device_action(false, true, true),
            DeviceAction::FinalizeAndRebuild
        );
        assert_eq!(device_action(false, true, false), DeviceAction::Rebuild);
        assert_eq!(device_action(true, true, true), DeviceAction::Keep);
        assert_eq!(device_action(true, true, false), DeviceAction::Rebuild);
        assert_eq!(device_action(true, false, true), DeviceAction::Keep);
    }

    #[derive(Default)]
    struct RecordedEvents(Mutex<Vec<AudioEvent>>);

    impl crate::audio::AudioEventSink for RecordedEvents {
        fn emit(&self, event: AudioEvent) {
            self.0.lock().expect("event lock").push(event);
        }
    }

    #[test]
    fn level_scheduler_emits_once_per_30hz_window() {
        let events = Arc::new(RecordedEvents::default());
        let (commands, receiver) = mpsc::channel();
        let mut controller = AudioController::new(receiver, commands, events.clone());
        controller.recording = true;
        controller.last_level_emit = Instant::now() - LEVEL_INTERVAL;

        controller.emit_level_if_due();
        controller.emit_level_if_due();

        let events = events.0.lock().expect("event lock");
        assert_eq!(events.len(), 1);
        match &events[0] {
            AudioEvent::Level(level) => {
                assert_eq!(level.bars.len(), 16);
                assert!(level.rms.is_finite());
                assert!(level.peak.is_finite());
            }
            AudioEvent::DeviceChanged(_) => panic!("unexpected device event"),
        }
    }

    #[test]
    fn device_changed_event_uses_camel_case_fields() {
        let payload = serde_json::to_value(AudioDeviceChangedEvent {
            active_device: "default-mic".to_string(),
            available_devices: devices(),
        })
        .expect("serialize event");
        assert!(payload.get("activeDevice").is_some());
        assert!(payload["availableDevices"][0].get("isDefault").is_some());
        assert!(payload.get("active_device").is_none());
        assert!(payload["availableDevices"][0].get("is_default").is_none());
    }

    /// Explicit hardware smoke test: `cargo test ... real_microphone -- --ignored`.
    /// No samples are written to disk or logged.
    #[test]
    #[ignore = "requires a real microphone and may activate the OS recording indicator"]
    fn real_microphone_arm_pre_roll_capture_and_stop() {
        let engine = CpalAudioEngine::new(Arc::new(crate::audio::NullAudioEventSink));
        if engine.list_input_devices().expect("enumerate").is_empty() {
            return;
        }
        engine.arm(None).expect("arm default microphone");
        thread::sleep(Duration::from_millis(300));
        engine.start(None).expect("start recording");
        thread::sleep(Duration::from_millis(100));
        let clip = engine.stop().expect("stop recording");
        assert_eq!(clip.sample_rate, super::super::TARGET_SAMPLE_RATE);
        assert!(clip.samples.len() >= super::super::PRE_ROLL_SAMPLES + 1_600);
        assert!(clip.samples.len() < 32_000);
        engine.cancel().expect("leave recording state");
    }
}
